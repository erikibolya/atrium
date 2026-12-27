//! A human decision applies to the round and preview that were presented.

use super::*;

async fn decide(
    app: &TestApp,
    session: &p207::Session,
    project: Uuid,
    rendered: &p407::RenderedVariant,
    body: Value,
) -> p207::TestResponse {
    let path = if body.get("variant_id").is_some() {
        "/decisions".to_owned()
    } else {
        format!("/variants/{}/decisions", rendered.variant_id)
    };
    send_json(
        app,
        Method::POST,
        &p406::study_child_url(project, rendered.study_id, &path),
        session.mutation_headers(),
        Some(&body),
    )
    .await
}

async fn untouched(app: &TestApp, study: Uuid) {
    let result: (String, i64, i64, i64) = sqlx::query_as(
        "SELECT state,
          (SELECT count(*) FROM design_decisions WHERE study_id=s.id),
          (SELECT count(*) FROM design_handoffs WHERE study_id=s.id),
          (SELECT count(*) FROM tasks WHERE design_study_id=s.id)
         FROM design_studies s WHERE s.id=$1",
    )
    .bind(study)
    .fetch_one(&app.pool)
    .await
    .unwrap();
    assert_eq!(result, ("variants_ready".to_owned(), 0, 0, 0));
}

#[tokio::test]
async fn approval_requirement_changed_during_handoff_cannot_start_a_task() {
    let Some(db) = migrated_test_db_or_skip("approval_during_handoff").await else {
        return;
    };
    let app = TestApp::new(&db, 2 * 1024 * 1024);
    let (owner, manager, author, _, _, _, project, _, _, _, member, ..) =
        p406::seed_design_project(&app).await;
    let rendered = render_one_variant(
        &app,
        manager,
        &member,
        project,
        b"<html><body>Draft</body></html>",
    )
    .await;
    let approve = || {
        decide(
            &app,
            &member,
            project,
            &rendered,
            json!({"decision":"approve_variant"}),
        )
    };
    let stale = support::db::during_write(&app.pool, "design_handoffs", approve(), async {
        sqlx::query("UPDATE project_memberships SET task_approver_id=$3 WHERE project_id=$1 AND account_id=$2 RETURNING role")
            .bind(project).bind(author).bind(owner).fetch_one(&app.pool).await.unwrap();
    }).await;
    assert_eq!(stale.status, StatusCode::CONFLICT);
    untouched(&app, rendered.study_id).await;
    let retry = approve().await;
    assert_eq!(retry.status, StatusCode::OK, "{}", retry.text);
    let result: (String, Option<Uuid>, i64, i64) = sqlx::query_as(
        "SELECT status,pending_approver_id,
         (SELECT count(*) FROM worker_commands WHERE kind='run_task'),
         (SELECT count(*) FROM budget_reservations WHERE status='active')
         FROM tasks WHERE design_study_id=$1",
    )
    .bind(rendered.study_id)
    .fetch_one(&app.pool)
    .await
    .unwrap();
    assert_eq!(result, ("backlog".to_owned(), Some(owner), 0, 0));
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn preview_expiring_during_handoff_cannot_approve_or_fund_an_implementation() {
    delayed_approval(true).await;
}

#[tokio::test]
async fn delayed_variant_approval_requires_the_original_active_session() {
    delayed_approval(false).await;
}

async fn delayed_approval(expire_preview: bool) {
    let Some(db) = migrated_test_db_or_skip("delayed_design_approval").await else {
        return;
    };
    let clock = std::sync::Arc::new(atrium_server::auth::ManualClock::new(
        OffsetDateTime::now_utc(),
    ));
    let app = TestApp::with_clock(&db, 2 * 1024 * 1024, clock.clone());
    let (_, manager, _, _, _, _, project, _, _, _, member, ..) =
        p406::seed_design_project(&app).await;
    let rendered = render_one_variant(
        &app,
        manager,
        &member,
        project,
        b"<html><body>Draft</body></html>",
    )
    .await;
    let mut body = json!({"decision":"approve_variant"});
    if expire_preview {
        body["variant_id"] = json!(rendered.variant_id);
    }
    let post = decide(&app, &member, project, &rendered, body);
    if expire_preview {
        let response = support::db::expire_during_write(
            &app.pool,
            &clock,
            rendered.preview_artifact_id,
            "design_handoffs",
            post,
        )
        .await;
        assert_eq!(response.status, StatusCode::CONFLICT);
    } else {
        let response = support::db::during_write(&app.pool, "design_handoffs", post, async {
            sqlx::query("UPDATE sessions SET revoked_at=now() WHERE revoked_at IS NULL")
                .execute(&app.pool)
                .await
                .unwrap();
        })
        .await;
        assert_eq!(response.status, StatusCode::UNAUTHORIZED);
    }
    untouched(&app, rendered.study_id).await;
    let intact: bool = sqlx::query_scalar(
        "SELECT state='ready' AND NOT EXISTS(SELECT FROM budget_reservations WHERE status='active')
           AND NOT EXISTS(SELECT FROM worker_commands WHERE kind='run_task')
           AND NOT EXISTS(SELECT FROM events WHERE type='design.handoff_created')
         FROM design_variants WHERE id=$1",
    )
    .bind(rendered.variant_id)
    .fetch_one(&app.pool)
    .await
    .unwrap();
    assert!(intact);
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn a_ready_variant_from_an_older_round_cannot_change_the_new_round() {
    let Some(db) = migrated_test_db_or_skip("decision_stale_round").await else {
        return;
    };
    let app = TestApp::new(&db, 2 * 1024 * 1024);
    let (_, manager, _, _, _, _, project, _, _, _, member, ..) =
        p406::seed_design_project(&app).await;
    let rendered = render_one_variant(
        &app,
        manager,
        &member,
        project,
        b"<html><body>First draft</body></html>",
    )
    .await;
    sqlx::query(
        "INSERT INTO design_rounds(id,study_id,round_number,brief_snapshot)
         VALUES(gen_random_uuid(),$1,2,'New material')",
    )
    .bind(rendered.study_id)
    .execute(&app.pool)
    .await
    .unwrap();
    for action in ["approve_variant", "reject_variant", "request_revision"] {
        let response = decide(
            &app, &member, project, &rendered,
            json!({"decision":action, "variant_id":rendered.variant_id, "feedback":"Old selection"}),
        )
        .await;
        assert_eq!(response.status, StatusCode::CONFLICT, "{action}");
    }
    untouched(&app, rendered.study_id).await;
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn decisions_wait_for_recovery_and_pin_the_rebuilt_variant_revision() {
    let Some(db) = migrated_test_db_or_skip("decision_preview_revision").await else {
        return;
    };
    let app = TestApp::new(&db, 2 * 1024 * 1024);
    let (_, manager, _, _, _, _, project, _, _, admin, member, ..) =
        p406::seed_design_project(&app).await;
    let rendered = render_one_variant(
        &app,
        manager,
        &member,
        project,
        b"<html><body>First draft</body></html>",
    )
    .await;
    let study_id = rendered.study_id;
    let variant_id = rendered.variant_id;
    let revision: i64 = sqlx::query_scalar("SELECT revision FROM design_studies WHERE id=$1")
        .bind(study_id)
        .fetch_one(&app.pool)
        .await
        .unwrap();
    soft_delete_artifact(&app, rendered.preview_artifact_id).await;
    let rebuild = send_rebuild(&app, admin.mutation_headers(), project, variant_id).await;
    assert_eq!(rebuild.status, StatusCode::OK, "{}", rebuild.text);
    let post = async |body| decide(&app, &member, project, &rendered, body).await;
    let approve = json!({"decision":"approve_variant","expected_revision":revision});
    assert_eq!(post(approve.clone()).await.status, StatusCode::CONFLICT);
    let command = p406::claim_design_render(&app, &rendered.token, rendered.worker_id).await;
    let revise = send_json(
        &app,
        Method::POST,
        &p406::study_child_url(project, study_id, "/decisions"),
        member.mutation_headers(),
        Some(&json!({"decision":"request_revision","feedback":"Later"})),
    )
    .await;
    assert_eq!(revise.status, StatusCode::CONFLICT);
    untouched(&app, study_id).await;
    let done = complete_rebuild_with_preview(
        &app,
        &rendered.token,
        rendered.worker_id,
        &command,
        b"<html><body>Rebuilt draft</body></html>",
    )
    .await;
    assert_eq!(done.status, StatusCode::OK, "{}", done.text);
    let variants = send_json(
        &app,
        Method::GET,
        &p406::study_child_url(project, study_id, "/variants"),
        member.read_headers(),
        None,
    )
    .await;
    assert_eq!(variants.body["items"][0]["revision"], 2);
    // Both endpoints must reject a stale or unversioned decision after a rebuild.
    for with_id in [false, true] {
        let mut stale = approve.clone();
        if with_id {
            stale["variant_id"] = json!(variant_id);
        }
        post(stale.clone())
            .await
            .assert_error(StatusCode::CONFLICT, "revision_conflict");
        stale["expected_variant_revision"] = json!(1);
        post(stale)
            .await
            .assert_error(StatusCode::CONFLICT, "revision_conflict");
    }
    untouched(&app, study_id).await;
    let mut current = approve;
    current["expected_variant_revision"] = json!(2);
    let approved = post(current.clone()).await;
    assert_eq!(approved.status, StatusCode::OK, "{}", approved.text);
    assert_eq!(
        approved.body["decision"]["policy_snapshot"]["variant_revision"],
        2
    );
    assert_eq!(
        approved.body["decision"]["policy_snapshot"]["study_revision"],
        revision
    );
    let replay = post(current).await;
    assert_eq!(replay.status, StatusCode::OK, "{}", replay.text);
    assert_eq!(
        replay.body["implementation_task_id"],
        approved.body["implementation_task_id"]
    );
    assert_eq!(
        replay.body["decision"]["id"],
        approved.body["decision"]["id"]
    );
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn a_changed_brief_is_not_approved_through_an_older_preview() {
    let Some(db) = migrated_test_db_or_skip("decision_stale_brief").await else {
        return;
    };
    let app = TestApp::new(&db, 2 * 1024 * 1024);
    let (_, manager, _, _, _, _, project, _, _, _, member, ..) =
        p406::seed_design_project(&app).await;
    let rendered = render_one_variant(
        &app,
        manager,
        &member,
        project,
        b"<html><body>Old brief</body></html>",
    )
    .await;
    sqlx::query("UPDATE design_studies SET brief='Unrendered text' WHERE id=$1")
        .bind(rendered.study_id)
        .execute(&app.pool)
        .await
        .unwrap();
    let response = decide(
        &app,
        &member,
        project,
        &rendered,
        json!({"decision":"approve_variant"}),
    )
    .await;
    assert_eq!(response.status, StatusCode::CONFLICT);
    untouched(&app, rendered.study_id).await;
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn replay_cannot_accept_another_decision_or_disclose_the_original_feedback() {
    let Some(db) = migrated_test_db_or_skip("decision_replay_identity").await else {
        return;
    };
    let app = TestApp::new(&db, 2 * 1024 * 1024);
    let (_, manager, _, _, _, _, project, _, _, admin, member, ..) =
        p406::seed_design_project(&app).await;
    let rendered = render_one_variant(
        &app,
        manager,
        &member,
        project,
        b"<html><body>First draft</body></html>",
    )
    .await;
    let revision: i64 = sqlx::query_scalar("SELECT revision FROM design_studies WHERE id=$1")
        .bind(rendered.study_id)
        .fetch_one(&app.pool)
        .await
        .unwrap();
    let approve = json!({"decision":"approve_variant","expected_revision":revision,"feedback":"Original note"});
    let post = async |body| decide(&app, &member, project, &rendered, body).await;
    let saved = post(approve.clone()).await;
    assert_eq!(saved.status, StatusCode::OK, "{}", saved.text);
    let another = decide(&app, &admin, project, &rendered, approve.clone()).await;
    assert_eq!(another.status, StatusCode::CONFLICT);
    assert!(!another.text.contains("Original note"));
    let mut different = approve.clone();
    different["feedback"] = json!("Another note");
    assert_eq!(post(different).await.status, StatusCode::CONFLICT);
    let mut stale = approve.clone();
    stale["expected_revision"] = json!(revision - 1);
    assert_eq!(post(stale).await.status, StatusCode::CONFLICT);
    let mut newer = approve.clone();
    newer["expected_variant_revision"] = json!(2);
    assert_eq!(post(newer).await.status, StatusCode::CONFLICT);
    let replay = post(approve).await;
    assert_eq!(replay.status, StatusCode::OK, "{}", replay.text);
    assert_eq!(replay.body, saved.body);
    assert_eq!(capture::count_rows(&app.pool, "design_decisions").await, 1);
    assert_eq!(capture::count_rows(&app.pool, "design_handoffs").await, 1);
    db.cleanup().await.unwrap();
}
