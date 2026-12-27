//! Design approval, evidence recovery and queue admission use independent gates.

use super::*;
use p407::{RenderedVariant, artifact_storage_key, blob_path};

async fn queue(app: &TestApp, session: &p207::Session, task: Uuid) -> p207::TestResponse {
    send_json(
        app,
        Method::POST,
        &format!("/api/v1/tasks/{task}/queue"),
        session.mutation_headers(),
        Some(&json!({})),
    )
    .await
}

async fn counts(app: &TestApp, task: Uuid) -> (i64, i64) {
    sqlx::query_as(
        "SELECT count(*) FILTER (WHERE kind='run_task'),
                          count(*) FILTER (WHERE kind='merge_run')
                   FROM worker_commands WHERE task_id=$1",
    )
    .bind(task)
    .fetch_one(&app.pool)
    .await
    .unwrap()
}

async fn rebuild(app: &TestApp, admin: &p207::Session, project: Uuid, rendered: &RenderedVariant) {
    let response = send_rebuild(app, admin.mutation_headers(), project, rendered.variant_id).await;
    assert_eq!(response.status, StatusCode::OK, "{}", response.text);
    let command = p406::claim_design_render(app, &rendered.token, rendered.worker_id).await;
    let result = complete_rebuild_with_preview(
        app,
        &rendered.token,
        rendered.worker_id,
        &command,
        b"<html><body>Recovered preview</body></html>",
    )
    .await;
    assert_eq!(result.status, StatusCode::OK, "{}", result.text);
    let replay = send_json(
        app,
        Method::GET,
        &p406::study_child_url(project, rendered.study_id, "/decision-handoff"),
        admin.read_headers(),
        None,
    )
    .await;
    assert_eq!(replay.status, StatusCode::OK, "{}", replay.text);
    assert_eq!(replay.body["handoff"]["pending_rebuild"], false);
}

async fn check_review_refs(app: &TestApp, task: Uuid, rendered: &RenderedVariant) {
    let (review, approved, preview, screenshot): (Value, Value, Uuid, Uuid) = sqlx::query_as(
        "SELECT t.design_review_refs,h.selected_snapshot,v.preview_artifact_id,v.screenshot_artifact_id
           FROM tasks t JOIN design_handoffs h ON h.id=t.design_handoff_id
           JOIN design_variants v ON v.id=t.design_variant_id
           WHERE t.id=$1 AND h.implementation_task_id=t.id AND h.decision_id=t.design_decision_id
             AND h.variant_id=v.id AND NOT h.pending_rebuild"
    ).bind(task).fetch_one(&app.pool).await.unwrap();
    assert_eq!(review["pending_rebuild"], false);
    assert!(
        approved["references"]
            .as_array()
            .unwrap()
            .iter()
            .any(|item| item["artifact_id"] == rendered.preview_artifact_id.to_string())
    );
    assert_ne!(preview, rendered.preview_artifact_id);
    let refs = review["artifact_refs"].as_array().unwrap();
    assert_eq!(refs.len(), 2);
    for (role, id) in [("preview", preview), ("screenshot", screenshot)] {
        let expected: String = sqlx::query_scalar(
            "SELECT a.sha256 FROM design_handoff_references r JOIN artifacts a ON a.id=r.artifact_id
             WHERE r.role=$1 AND r.artifact_id=$2 AND a.deleted_at IS NULL")
            .bind(role).bind(id).fetch_one(&app.pool).await.unwrap();
        let item = refs.iter().find(|item| item["role"] == role).unwrap();
        assert_eq!(item["missing"], false);
        assert_eq!(item["artifact_id"], id.to_string());
        assert_eq!(item["sha256"], expected);
    }
}

#[tokio::test]
async fn preview_expiring_during_owner_approval_leaves_the_task_in_backlog() {
    let Some(db) = migrated_test_db_or_skip("expiring_design_owner_approval").await else {
        return;
    };
    let clock = std::sync::Arc::new(atrium_server::auth::ManualClock::new(
        OffsetDateTime::now_utc(),
    ));
    let app = TestApp::with_clock(&db, 2 * 1024 * 1024, clock.clone());
    let (owner, manager, member_id, _, _, _, project, _, session, _, member, ..) =
        p406::seed_design_project(&app).await;
    let policy = send_json(
        &app,
        Method::PATCH,
        &format!("/api/v1/projects/{project}/memberships/{member_id}"),
        session.mutation_headers(),
        Some(&json!({"role":"member","require_task_approval":true})),
    )
    .await;
    assert_eq!(policy.status, StatusCode::OK, "{}", policy.text);
    let rendered = render_one_variant(
        &app,
        manager,
        &member,
        project,
        b"<html><body>Draft</body></html>",
    )
    .await;
    approve_variant_decision(
        &app,
        &member,
        project,
        rendered.study_id,
        rendered.variant_id,
    )
    .await;
    let handoff = create_handoff(&app, &member, project, rendered.study_id).await;
    let task: Uuid = serde_json::from_value(handoff["implementation_task"]["id"].clone()).unwrap();
    let revision = handoff["implementation_task"]["revision"].as_i64().unwrap();
    let response = support::db::expire_during_write(
        &app.pool,
        &clock,
        rendered.preview_artifact_id,
        "budget_reservations",
        queue(&app, &session, task),
    )
    .await;
    assert_eq!(response.status, StatusCode::CONFLICT);
    let intact: bool = sqlx::query_scalar(
        "SELECT status='backlog' AND pending_approver_id=$2 AND revision=$3
             AND NOT EXISTS(SELECT FROM budget_reservations WHERE task_id=$1)
             AND NOT EXISTS(SELECT FROM worker_commands WHERE task_id=$1)
         FROM tasks WHERE id=$1",
    )
    .bind(task)
    .bind(owner)
    .bind(revision)
    .fetch_one(&app.pool)
    .await
    .unwrap();
    assert!(intact);
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn approving_a_design_does_not_approve_a_members_task() {
    let Some(db) = migrated_test_db_or_skip("design_owner_approval").await else {
        return;
    };
    let app = TestApp::new(&db, 2 * 1024 * 1024);
    let (owner, manager, member_id, _, _, _, project, _, owner_session, admin, member, ..) =
        p406::seed_design_project(&app).await;
    let policy = send_json(
        &app,
        Method::PATCH,
        &format!("/api/v1/projects/{project}/memberships/{member_id}"),
        owner_session.mutation_headers(),
        Some(&json!({"role":"member","require_task_approval":true})),
    )
    .await;
    assert_eq!(policy.status, StatusCode::OK, "{}", policy.text);
    assert_eq!(policy.body["task_approver_id"], owner.to_string());
    let rendered = render_one_variant(
        &app,
        manager,
        &member,
        project,
        b"<html><body>Owner gate</body></html>",
    )
    .await;
    let decision = approve_variant_decision(
        &app,
        &member,
        project,
        rendered.study_id,
        rendered.variant_id,
    )
    .await;
    let handoff = create_handoff(&app, &member, project, rendered.study_id).await;
    assert_eq!(handoff["handoff"]["decision_id"], decision.to_string());
    assert_eq!(handoff["implementation_task"]["status"], "backlog");
    assert_eq!(
        handoff["implementation_task"]["pending_approver_id"],
        owner.to_string()
    );
    let task = Uuid::parse_str(handoff["implementation_task"]["id"].as_str().unwrap()).unwrap();
    assert_eq!(counts(&app, task).await, (0, 0));
    for denied in [&member, &admin] {
        assert_eq!(
            queue(&app, denied, task).await.status,
            StatusCode::FORBIDDEN
        );
    }
    // Losing an artifact after approval must also roll back a queue-time approval.
    let key = artifact_storage_key(&app, rendered.preview_artifact_id).await;
    std::fs::write(blob_path(&app, &key), b"corrupted after the decision").unwrap();
    assert_eq!(
        queue(&app, &owner_session, task).await.status,
        StatusCode::CONFLICT
    );
    assert_eq!(counts(&app, task).await, (0, 0));
    rebuild(&app, &admin, project, &rendered).await;
    check_review_refs(&app, task, &rendered).await;
    let replay = create_handoff(&app, &member, project, rendered.study_id).await;
    assert_eq!(
        replay["implementation_task"]["pending_approver_id"],
        owner.to_string()
    );
    assert_eq!(replay["implementation_task"]["status"], "backlog");
    assert_eq!(counts(&app, task).await, (0, 0));
    let approved = queue(&app, &owner_session, task).await;
    assert_eq!(approved.status, StatusCode::OK, "{}", approved.text);
    assert_eq!(approved.body["task"]["status"], "ready");
    assert_eq!(counts(&app, task).await, (1, 0));
    assert_eq!(capture::count_rows(&app.pool, "design_decisions").await, 1);
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn missing_proof_holds_work_until_a_complete_rebuild() {
    let Some(db) = migrated_test_db_or_skip("design_missing_proof").await else {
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
        b"<html><body>Missing proof</body></html>",
    )
    .await;
    soft_delete_artifact(&app, rendered.preview_artifact_id).await;
    approve_variant_decision(
        &app,
        &member,
        project,
        rendered.study_id,
        rendered.variant_id,
    )
    .await;
    let before = create_handoff(&app, &member, project, rendered.study_id).await;
    let task = Uuid::parse_str(before["implementation_task"]["id"].as_str().unwrap()).unwrap();
    assert_eq!(before["handoff"]["pending_rebuild"], true);
    assert_eq!(before["implementation_task"]["status"], "backlog");
    assert_eq!(counts(&app, task).await, (0, 0));
    assert_eq!(queue(&app, &admin, task).await.status, StatusCode::CONFLICT);
    let audit: bool = sqlx::query_scalar(
        "SELECT (metadata->>'task_queued')::boolean FROM audit_events WHERE action='design.handoff.created'")
        .fetch_one(&app.pool).await.unwrap();
    assert!(!audit);
    rebuild(&app, &admin, project, &rendered).await;
    check_review_refs(&app, task, &rendered).await;
    let after = create_handoff(&app, &member, project, rendered.study_id).await;
    assert_eq!(after["implementation_task"]["id"], task.to_string());
    assert_eq!(after["implementation_task"]["status"], "ready");
    assert_eq!(after["implementation_task"]["attempts_used"], 0);
    assert_eq!(counts(&app, task).await, (1, 0));
    let restored: Vec<Value> = sqlx::query_scalar(
        "SELECT payload FROM events WHERE project_id=$1 AND type='design.handoff_restored'",
    )
    .bind(project)
    .fetch_all(&app.pool)
    .await
    .unwrap();
    assert_eq!(restored.len(), 1);
    let payload: atrium_contracts::design::DesignHandoffEventPayload =
        serde_json::from_value(restored[0].clone()).unwrap();
    assert_eq!(payload.implementation_task_id.as_uuid(), task);
    assert_eq!(payload.variant_id.as_uuid(), rendered.variant_id);
    assert_eq!(payload.handoff_id.to_string(), before["handoff"]["id"]);
    assert!(!payload.pending_rebuild);
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn task_description_has_the_actual_study_id_and_no_title_in_its_place() {
    let Some(db) = migrated_test_db_or_skip("design_task_identity").await else {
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
        b"<html><body>Study identity</body></html>",
    )
    .await;
    approve_variant_decision(
        &app,
        &member,
        project,
        rendered.study_id,
        rendered.variant_id,
    )
    .await;
    let handoff = create_handoff(&app, &member, project, rendered.study_id).await;
    let description = handoff["implementation_task"]["description"]
        .as_str()
        .unwrap();
    assert!(
        description.contains(&format!("Study id: {}", rendered.study_id)),
        "{description}"
    );
    assert!(description.contains(&format!("Variant id: {}", rendered.variant_id)));
    db.cleanup().await.unwrap();
}

async fn invalid_blob(case: &str) {
    let Some(db) = migrated_test_db_or_skip(case).await else {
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
        b"<html><body>Metadata alone</body></html>",
    )
    .await;
    let key = artifact_storage_key(&app, rendered.preview_artifact_id).await;
    match case {
        "handoff_expired" => {
            sqlx::query("UPDATE artifacts SET retention_until=now() WHERE id=$1")
                .bind(rendered.preview_artifact_id)
                .execute(&app.pool)
                .await
                .unwrap();
        }
        "handoff_missing" => std::fs::remove_file(blob_path(&app, &key)).unwrap(),
        "handoff_corrupt" => {
            std::fs::write(blob_path(&app, &key), vec![0; rendered.preview_html.len()]).unwrap();
        }
        _ => unreachable!(),
    }
    approve_variant_decision(
        &app,
        &member,
        project,
        rendered.study_id,
        rendered.variant_id,
    )
    .await;
    let handoff = create_handoff(&app, &member, project, rendered.study_id).await;
    assert_eq!(handoff["handoff"]["pending_rebuild"], true);
    assert_eq!(handoff["implementation_task"]["status"], "backlog");
    assert_eq!(
        handoff["handoff"]["references"].as_array().unwrap().len(),
        1
    );
    assert_eq!(handoff["handoff"]["references"][0]["role"], "screenshot");
    let task = Uuid::parse_str(handoff["implementation_task"]["id"].as_str().unwrap()).unwrap();
    assert_eq!(counts(&app, task).await, (0, 0));
    if case == "handoff_missing" {
        // The selected snapshot was incomplete at approval, so returning
        // a blob alone cannot create a new live reference on the user's behalf.
        std::fs::write(blob_path(&app, &key), &rendered.preview_html).unwrap();
        atrium_server::supervisor::SupervisorService::new(app.pool.clone())
            .with_artifact_store(app.state.artifact_store())
            .tick(OffsetDateTime::now_utc())
            .await
            .unwrap();
        assert_eq!(
            queue(&app, &member, task).await.status,
            StatusCode::CONFLICT
        );
        let after = create_handoff(&app, &member, project, rendered.study_id).await;
        assert_eq!(after["handoff"]["pending_rebuild"], true);
        assert_eq!(
            after["handoff"]["references"],
            handoff["handoff"]["references"]
        );
        assert_eq!(after["implementation_task"]["status"], "backlog");
        assert_eq!(counts(&app, task).await, (0, 0));
    }
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn handoff_holds_missing_blobs() {
    invalid_blob("handoff_missing").await;
}

#[tokio::test]
async fn handoff_holds_corrupted_blobs() {
    invalid_blob("handoff_corrupt").await;
}

#[tokio::test]
async fn handoff_holds_expired_blobs() {
    invalid_blob("handoff_expired").await;
}

#[tokio::test]
async fn approval_requires_the_entire_selected_manifest_even_if_variant_metadata_was_lost() {
    for case in [
        "missing_screenshot",
        "missing_asset",
        "aliased_path",
        "changed_viewport",
    ] {
        let Some(db) = migrated_test_db_or_skip(&format!("handoff_{case}")).await else {
            return;
        };
        let app = TestApp::new(&db, 2 * 1024 * 1024);
        let (_, manager, _, _, _, _, project, _, _, admin, member, ..) =
            p406::seed_design_project(&app).await;
        let token = p407::worker_token(&app, manager, project).await;
        let rendered = p407::render_with_assets(
            &app,
            &member,
            project,
            b"<html><body>Complete preview</body></html>",
            token,
            &[("a.txt", b"First"), ("b.txt", b"Second")],
        )
        .await;
        let damage = match case {
            "missing_screenshot" => {
                "UPDATE design_variants SET screenshot_artifact_id=NULL,metadata=metadata #- '{artifacts,1}' WHERE id=$1"
            }
            "missing_asset" => {
                "UPDATE design_variants SET metadata=metadata #- '{artifacts,3}' WHERE id=$1"
            }
            "aliased_path" => {
                "UPDATE design_variants SET metadata=jsonb_set(metadata,'{artifacts,3}',metadata#>'{artifacts,2}') WHERE id=$1"
            }
            "changed_viewport" => {
                "UPDATE design_variants SET viewport=jsonb_set(viewport,'{width}','800') WHERE id=$1"
            }
            _ => unreachable!(),
        };
        sqlx::query(sqlx::AssertSqlSafe(damage))
            .bind(rendered.variant_id)
            .execute(&app.pool)
            .await
            .unwrap();
        approve_variant_decision(
            &app,
            &member,
            project,
            rendered.study_id,
            rendered.variant_id,
        )
        .await;
        let handoff = create_handoff(&app, &member, project, rendered.study_id).await;
        assert_eq!(handoff["handoff"]["pending_rebuild"], true, "{case}");
        assert_eq!(handoff["implementation_task"]["status"], "backlog");
        let task = Uuid::parse_str(handoff["implementation_task"]["id"].as_str().unwrap()).unwrap();
        assert_eq!(queue(&app, &admin, task).await.status, StatusCode::CONFLICT);
        assert_eq!(counts(&app, task).await, (0, 0));
        if case != "changed_viewport" {
            let response =
                send_rebuild(&app, admin.mutation_headers(), project, rendered.variant_id).await;
            assert_eq!(response.status, StatusCode::OK, "{}", response.text);
            let command =
                p406::claim_design_render(&app, &rendered.token, rendered.worker_id).await;
            let result = p407::complete_rebuild_with_assets(
                &app,
                &rendered.token,
                rendered.worker_id,
                &command,
                &rendered.preview_html,
                &rendered.screenshot_png,
                &[("a.txt", b"First")],
            )
            .await;
            assert_eq!(result.status, StatusCode::OK, "{}", result.text);
            let row = preview_rebuild_row(&app, rendered.variant_id).await;
            assert_eq!(row.get::<String, _>("state"), "failed", "{case}");
            assert_eq!(counts(&app, task).await, (0, 0));
        }
        db.cleanup().await.unwrap();
    }
}

#[tokio::test]
async fn no_original_links_in_a_generated_description_can_be_repaired_without_editing_owner_text() {
    for edited in [false, true] {
        let Some(db) = migrated_test_db_or_skip("design_proof_empty_links").await else {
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
            b"<html><body>Recoverable links</body></html>",
        )
        .await;
        sqlx::query("UPDATE design_variants SET screenshot_artifact_id=NULL,metadata=metadata-'artifacts' WHERE id=$1")
            .bind(rendered.variant_id).execute(&app.pool).await.unwrap();
        approve_variant_decision(
            &app,
            &member,
            project,
            rendered.study_id,
            rendered.variant_id,
        )
        .await;
        let before = create_handoff(&app, &member, project, rendered.study_id).await;
        assert_eq!(before["handoff"]["pending_rebuild"], true);
        let task = Uuid::parse_str(before["implementation_task"]["id"].as_str().unwrap()).unwrap();
        if edited {
            sqlx::query("UPDATE tasks SET description=description || ' (with my own changes)',revision=revision+1 WHERE id=$1")
                .bind(task).execute(&app.pool).await.unwrap();
        }
        let old: String = sqlx::query_scalar("SELECT description FROM tasks WHERE id=$1")
            .bind(task)
            .fetch_one(&app.pool)
            .await
            .unwrap();
        assert!(!old.contains("Reference ("));
        rebuild(&app, &admin, project, &rendered).await;
        let (description,preview,screenshot,snapshot):(String,Uuid,Uuid,Value)=sqlx::query_as(
            "SELECT t.description,v.preview_artifact_id,v.screenshot_artifact_id,h.selected_snapshot
             FROM tasks t JOIN design_variants v ON v.id=t.design_variant_id
             JOIN design_handoffs h ON h.id=t.design_handoff_id WHERE t.id=$1 AND t.status='ready'")
            .bind(task).fetch_one(&app.pool).await.unwrap();
        assert_eq!(snapshot["references"], json!([]));
        if edited {
            assert_eq!(description, old);
        } else {
            assert!(description.starts_with(&old));
            assert!(
                description.contains(&format!("Reference (preview): artifact {preview}")),
                "{description}"
            );
            assert!(
                description.contains(&format!("Reference (screenshot): artifact {screenshot}"))
            );
        }
        assert_eq!(counts(&app, task).await, (1, 0));
        db.cleanup().await.unwrap();
    }
}

#[tokio::test]
async fn damaged_publication_cannot_reduce_the_rebuild_requirements() {
    for damage in ["manifest", "artifact_list", "worker_receipt"] {
        let Some(db) = migrated_test_db_or_skip("design_proof_bad_publication").await else {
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
            b"<html><body>Full publication</body></html>",
        )
        .await;
        approve_variant_decision(
            &app,
            &member,
            project,
            rendered.study_id,
            rendered.variant_id,
        )
        .await;
        sqlx::query("UPDATE design_variants SET screenshot_artifact_id=NULL, metadata=metadata #- '{artifacts,1}' WHERE id=$1")
            .bind(rendered.variant_id).execute(&app.pool).await.unwrap();
        let sql=match damage {
            "manifest"=>"UPDATE design_variants SET manifest=manifest #- '{variants,0,screenshot_path}' WHERE render_job_id=$1",
            "artifact_list"=>"UPDATE design_render_jobs SET artifact_refs=artifact_refs-1 WHERE id=$1",
            _=>"UPDATE worker_commands SET result=result #- '{result,manifest,variants,0,screenshot_path}'
                WHERE id=(SELECT command_id FROM design_render_jobs WHERE id=$1)",
        };
        assert_eq!(
            sqlx::query(sqlx::AssertSqlSafe(sql))
                .bind(rendered.design_job_id)
                .execute(&app.pool)
                .await
                .unwrap()
                .rows_affected(),
            1
        );
        let response =
            send_rebuild(&app, admin.mutation_headers(), project, rendered.variant_id).await;
        assert_eq!(response.status, StatusCode::OK, "{}", response.text);
        assert_eq!(response.body["job"]["state"], "unrecoverable", "{damage}");
        assert_eq!(response.body["job"]["failure_code"], "config_invalid");
        assert_eq!(response.body["job"]["attempt"], 0);
        assert_eq!(design_job_count_for_study(&app, rendered.study_id).await, 1);
        let view = send_json(
            &app,
            Method::GET,
            &p406::study_child_url(project, rendered.study_id, "/decision-handoff"),
            admin.read_headers(),
            None,
        )
        .await;
        assert_eq!(view.body["handoff"]["pending_rebuild"], true);
        db.cleanup().await.unwrap();
    }
}

#[tokio::test]
async fn damaged_rebuild_baseline_never_replaces_the_approved_variant() {
    for (started, damage) in [
        (false, "empty"),
        (false, "invalid"),
        (true, "subset"),
        (true, "hash"),
        (true, "publication"),
    ] {
        let Some(db) = migrated_test_db_or_skip("design_proof_damaged_baseline").await else {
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
            b"<html><body>Complete from the start</body></html>",
        )
        .await;
        soft_delete_artifact(&app, rendered.preview_artifact_id).await;
        approve_variant_decision(
            &app,
            &member,
            project,
            rendered.study_id,
            rendered.variant_id,
        )
        .await;
        let response =
            send_rebuild(&app, admin.mutation_headers(), project, rendered.variant_id).await;
        assert_eq!(response.body["job"]["state"], "queued", "{}", response.text);
        let command = if started {
            Some(p406::claim_design_render(&app, &rendered.token, rendered.worker_id).await)
        } else {
            None
        };
        let sql = match damage {
            "empty" => {
                "UPDATE preview_rebuild_jobs SET original_artifacts='[]' WHERE variant_id=$1"
            }
            "invalid" => {
                "UPDATE preview_rebuild_jobs SET original_artifacts='[{}]' WHERE variant_id=$1"
            }
            "subset" => {
                "UPDATE preview_rebuild_jobs SET original_artifacts=original_artifacts-1 WHERE variant_id=$1"
            }
            "hash" => {
                "UPDATE preview_rebuild_jobs SET original_artifacts=jsonb_set(original_artifacts,'{0,sha256}',original_artifacts#>'{1,sha256}') WHERE variant_id=$1"
            }
            _ => "UPDATE design_variants SET manifest=manifest - 'request_id' WHERE id=$1",
        };
        assert_eq!(
            sqlx::query(sqlx::AssertSqlSafe(sql))
                .bind(rendered.variant_id)
                .execute(&app.pool)
                .await
                .unwrap()
                .rows_affected(),
            1
        );
        if let Some(command) = command {
            let result = p407::complete_rebuild_with_assets(
                &app,
                &rendered.token,
                rendered.worker_id,
                &command,
                &rendered.preview_html,
                &rendered.screenshot_png,
                &[],
            )
            .await;
            assert_eq!(result.status, StatusCode::OK, "{}", result.text);
        } else {
            let claim=send_json(&app,Method::POST,"/api/v1/worker/claim",p406::worker_headers(&rendered.token),
                Some(&json!({"worker_id":rendered.worker_id,"supported_kinds":["design.render"],"available_slots":1,"wait_ms":0}))).await;
            assert_eq!(claim.status, StatusCode::NO_CONTENT, "{damage}");
        }
        let intact:bool=sqlx::query_scalar(
            "SELECT j.state='unrecoverable' AND j.failure_code='config_invalid' AND NOT j.retryable
                AND c.status=CASE WHEN $3 THEN 'failed' ELSE 'cancelled' END AND v.preview_artifact_id=$2 AND h.pending_rebuild
                AND d.task_attempts=0 AND d.infrastructure_attempts=0 AND t.status='backlog'
                AND (c.result->>'status'='succeeded' OR NOT $3)
             FROM preview_rebuild_jobs j JOIN worker_commands c ON c.id=j.command_id
             JOIN design_render_jobs d ON d.id=j.design_render_job_id JOIN design_variants v ON v.id=j.variant_id
             JOIN design_handoffs h ON h.variant_id=j.variant_id JOIN tasks t ON t.id=h.implementation_task_id WHERE v.id=$1")
            .bind(rendered.variant_id).bind(rendered.preview_artifact_id).bind(started)
            .fetch_one(&app.pool).await.unwrap();
        assert!(intact, "{damage}");
        db.cleanup().await.unwrap();
    }
}

#[tokio::test]
async fn identical_assets_still_require_every_published_path() {
    for complete in [true, false] {
        let Some(db) = migrated_test_db_or_skip("design_proof_identical_assets").await else {
            return;
        };
        let app = TestApp::new(&db, 2 * 1024 * 1024);
        let (_, manager, _, _, _, _, project, _, _, admin, member, ..) =
            p406::seed_design_project(&app).await;
        let token = p407::worker_token(&app, manager, project).await;
        let assets = [
            ("a.txt", b"The same".as_slice()),
            ("b.txt", b"The same".as_slice()),
        ];
        let rendered = p407::render_with_assets(
            &app,
            &member,
            project,
            b"<html><body>Assets</body></html>",
            token,
            &assets,
        )
        .await;
        soft_delete_artifact(&app, rendered.preview_artifact_id).await;
        approve_variant_decision(
            &app,
            &member,
            project,
            rendered.study_id,
            rendered.variant_id,
        )
        .await;
        let response =
            send_rebuild(&app, admin.mutation_headers(), project, rendered.variant_id).await;
        assert_eq!(response.status, StatusCode::OK, "{}", response.text);
        let command = p406::claim_design_render(&app, &rendered.token, rendered.worker_id).await;
        let result = p407::complete_rebuild_with_assets(
            &app,
            &rendered.token,
            rendered.worker_id,
            &command,
            &rendered.preview_html,
            &rendered.screenshot_png,
            if complete { &assets } else { &assets[..1] },
        )
        .await;
        assert_eq!(result.status, StatusCode::OK, "{}", result.text);
        let row = preview_rebuild_row(&app, rendered.variant_id).await;
        let handoff = create_handoff(&app, &member, project, rendered.study_id).await;
        assert_eq!(handoff["handoff"]["pending_rebuild"], !complete);
        if complete {
            assert_eq!(
                row.get::<Option<bool>, _>("content_hash_equivalent"),
                Some(true)
            );
            let provenance: Value = row.get("provenance");
            let matches = provenance["hash_matches"].as_array().unwrap();
            assert_eq!(matches.len(), 4);
            assert_eq!(
                matches[2]["original_artifact_id"],
                matches[3]["original_artifact_id"]
            );
            assert_ne!(matches[2]["path"], matches[3]["path"]);
        } else {
            assert_eq!(row.get::<String, _>("state"), "failed");
        }
        db.cleanup().await.unwrap();
    }
}

#[tokio::test]
async fn rebuild_compares_each_asset_by_path_even_when_reordered() {
    for case in ["reordered", "swapped", "renamed"] {
        let Some(db) = migrated_test_db_or_skip(&format!("rebuild_assets_{case}")).await else {
            return;
        };
        let app = TestApp::new(&db, 2 * 1024 * 1024);
        let (_, manager, _, _, _, _, project, _, _, admin, member, ..) =
            p406::seed_design_project(&app).await;
        let token = p407::worker_token(&app, manager, project).await;
        let first = ("a.txt", b"First asset".as_slice());
        let second = ("b.txt", b"Second asset".as_slice());
        let rendered = p407::render_with_assets(
            &app,
            &member,
            project,
            b"<html><body>Desktop</body></html>",
            token,
            &[first, second],
        )
        .await;
        soft_delete_artifact(&app, rendered.preview_artifact_id).await;
        approve_variant_decision(
            &app,
            &member,
            project,
            rendered.study_id,
            rendered.variant_id,
        )
        .await;
        let response =
            send_rebuild(&app, admin.mutation_headers(), project, rendered.variant_id).await;
        assert_eq!(response.status, StatusCode::OK, "{}", response.text);
        let command = p406::claim_design_render(&app, &rendered.token, rendered.worker_id).await;
        let assets = match case {
            "reordered" => [second, first],
            "swapped" => [(second.0, first.1), (first.0, second.1)],
            "renamed" => [("unrelated.txt", second.1), first],
            _ => unreachable!(),
        };
        let result = p407::complete_rebuild_with_assets(
            &app,
            &rendered.token,
            rendered.worker_id,
            &command,
            &rendered.preview_html,
            &rendered.screenshot_png,
            &assets,
        )
        .await;
        assert_eq!(result.status, StatusCode::OK, "{}", result.text);
        let row = preview_rebuild_row(&app, rendered.variant_id).await;
        if case == "renamed" {
            assert_eq!(row.get::<String, _>("state"), "failed");
            let handoff = create_handoff(&app, &member, project, rendered.study_id).await;
            assert_eq!(handoff["handoff"]["pending_rebuild"], true);
            assert_eq!(handoff["implementation_task"]["status"], "backlog");
        } else {
            assert_eq!(row.get::<String, _>("state"), "succeeded");
            let expected = case == "reordered";
            assert_eq!(
                row.get::<Option<bool>, _>("content_hash_equivalent"),
                Some(expected)
            );
            let provenance: Value = row.get("provenance");
            let matches: Vec<_> = provenance["hash_matches"]
                .as_array()
                .unwrap()
                .iter()
                .filter(|item| item["role"] == "asset")
                .collect();
            assert_eq!(matches.len(), 2);
            assert_ne!(
                matches[0]["original_artifact_id"],
                matches[1]["original_artifact_id"]
            );
            assert!(matches.iter().all(|item| item["equal"] == expected));
        }
        db.cleanup().await.unwrap();
    }
}

#[tokio::test]
async fn rebuild_without_the_original_screenshot_cannot_claim_equivalence() {
    let Some(db) = migrated_test_db_or_skip("rebuild_missing_role").await else {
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
        b"<html><body>Unchanged</body></html>",
    )
    .await;
    soft_delete_artifact(&app, rendered.screenshot_artifact_id).await;
    approve_variant_decision(
        &app,
        &member,
        project,
        rendered.study_id,
        rendered.variant_id,
    )
    .await;
    let response = send_rebuild(&app, admin.mutation_headers(), project, rendered.variant_id).await;
    assert_eq!(response.status, StatusCode::OK, "{}", response.text);
    let command = p406::claim_design_render(&app, &rendered.token, rendered.worker_id).await;
    let upload = p406::worker_upload_artifact(
        &app,
        &rendered.token,
        &command,
        "same.html",
        "preview_html",
        &rendered.preview_html,
    )
    .await;
    let path = "variants/desktop/index.html";
    let result = p406::design_render_result(
        command["payload"]["request_id"].as_str().unwrap(),
        "dev",
        vec![p406::manifest_variant(
            "desktop",
            "Desktop 1440",
            1440,
            900,
            path,
            None,
            &[path],
        )],
        vec![p406::manifest_artifact(
            path,
            "preview_html",
            "text/html",
            upload.body["sha256"].as_str().unwrap(),
            rendered.preview_html.len(),
            Some("desktop"),
        )],
    );
    for replay in [false, true] {
        let outcome = p406::send_command_result(
            &app,
            &rendered.token,
            rendered.worker_id,
            &command,
            "succeeded",
            Some(result.clone()),
            None,
        )
        .await;
        assert_eq!(outcome.status, StatusCode::OK, "{}", outcome.text);
        assert_eq!(
            outcome.header("x-atrium-idempotent-replay"),
            replay.then_some("true")
        );
    }
    let (state, preview, pending, class, attempts): (String, Uuid, bool, Option<String>, i32) = sqlx::query_as(
        "SELECT b.state,v.preview_artifact_id,h.pending_rebuild,b.failure_class,j.task_attempts
         FROM preview_rebuild_jobs b JOIN design_render_jobs j ON j.id=b.design_render_job_id
         JOIN design_variants v ON v.id=b.variant_id JOIN design_handoffs h ON h.variant_id=v.id WHERE v.id=$1")
        .bind(rendered.variant_id).fetch_one(&app.pool).await.unwrap();
    assert_eq!(state, "failed");
    assert_eq!(class.as_deref(), Some("infrastructure"));
    assert_eq!(attempts, 0);
    assert_eq!(preview, rendered.preview_artifact_id);
    assert!(pending);
    db.cleanup().await.unwrap();
}
