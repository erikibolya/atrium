//! HTTP comment threads on worker proofs and concurrent changes to the thread or grants.

mod p2_07_support;
#[path = "p5_02_support/mod.rs"]
mod p5_support;
mod support;

use atrium_contracts::scopes::Scope;
use atrium_server::tokens::{NewAgentToken, TokenKind, TokenRepository, generate_token};
use axum::http::{Method, StatusCode, header};
use p2_07_support::{
    add_membership, bearer_headers, file_part, login, multipart_request_body, seed_account,
    seed_project, send, send_json, text_part,
};
use p5_support::*;
use serde_json::json;
use support::db::{during_write, migrated_test_db_or_skip, wait_for_row_waiter};
use uuid::Uuid;

async fn upload(app: &P5App, owner: Uuid, project: Uuid, task: Uuid) -> (Uuid, Uuid, Uuid) {
    queue_task(&app.pool, task, owner).await;
    let worker = seed_worker(&app.pool, "comment-worker").await;
    let token = generate_token(TokenKind::Agent).unwrap();
    let id = Uuid::now_v7();
    TokenRepository::new(app.pool.clone())
        .create_agent_token(&NewAgentToken {
            id,
            name: "proof comments".into(),
            token_hash: token.token_hash,
            token_prefix: token.token_prefix,
            scopes: ["worker:execute", "worker:result"]
                .map(|s| Scope::parse(s).unwrap())
                .to_vec(),
            expires_at: None,
            project_ids: vec![project],
            team_ids: vec![],
            created_by: owner,
            created_at: time::OffsetDateTime::now_utc(),
        })
        .await
        .unwrap();
    sqlx::query("UPDATE agent_tokens SET worker_id=$1 WHERE id=$2")
        .bind(worker)
        .bind(id)
        .execute(&app.pool)
        .await
        .unwrap();
    let claim = claim_task(&app.pool, project, worker).await;
    let run = claim.run.unwrap().id;
    let metadata = json!({
        "schema_version":1,"annotations":[],"source_client":"worker",
        "artifacts":[{"kind":"screenshot","part_name":"artifact_0",
            "filename":"proof.png","mime":"image/png"}]
    });
    let (mime, body) = multipart_request_body(&[
        text_part("metadata", &metadata.to_string()),
        text_part("command_id", &claim.command.id.to_string()),
        text_part("lease_id", &claim.lease_id.to_string()),
        text_part("lease_token", &claim.lease_token),
        file_part(
            "artifact_0",
            Some("proof.png"),
            Some("image/png"),
            &png_bytes(320, 200, 1),
        ),
    ]);
    let mut headers = bearer_headers(&token.token);
    headers.insert(header::CONTENT_TYPE, mime.parse().unwrap());
    headers.insert("idempotency-key", "comments-proof".parse().unwrap());
    let path = format!("/api/v1/worker/runs/{run}/proof-rounds");
    let missing = send(
        app,
        Method::POST,
        &path,
        headers.clone(),
        Some(body.clone()),
    )
    .await;
    missing.assert_error(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
    assert_eq!(
        missing.body["error"]["details"]["issues"][0]["path"],
        "/capture_id"
    );
    let mut meta = screenshot_metadata(320, 200, vec![]);
    meta["task_id"] = json!(task);
    let session = login(app, "owner@example.test").await;
    let intake = upload_capture(
        app,
        project,
        &session.mutation_headers(),
        &meta,
        Some(&png_bytes(320, 200, 0)),
        None,
        None,
        "before.png",
        Some("image/png"),
    )
    .await;
    assert_eq!(intake.status, StatusCode::OK, "{}", intake.text);
    let capture = serde_json::from_value(intake.body["capture"]["id"].clone()).unwrap();
    headers.insert(
        "idempotency-key",
        "comments-proof-after-intake".parse().unwrap(),
    );
    let proof = send(app, Method::POST, &path, headers, Some(body)).await;
    assert_eq!(proof.status, StatusCode::OK, "{}", proof.text);
    assert_eq!(proof.body["round"]["capture_id"], json!(capture));
    let round = serde_json::from_value(proof.body["round"]["id"].clone()).unwrap();
    (run, round, capture)
}

#[tokio::test]
#[allow(clippy::too_many_lines)]
async fn proof_thread_keeps_run_task_and_private_reply_links() {
    let Some(db) = migrated_test_db_or_skip("proof_thread").await else {
        return;
    };
    let app = default_app(&db);
    let owner = seed_account(&app.pool, "owner@example.test", "owner").await;
    let project = seed_project(&app.pool, "proof-thread", owner).await;
    let task = create_task(
        &app.pool,
        project,
        owner,
        atrium_core::TaskKind::VisualTask,
        "Proof",
    )
    .await;
    let (run, round, capture) = upload(&app, owner, project, task).await;
    let viewer = seed_account(&app.pool, "viewer@example.test", "member").await;
    let author = login(&app, "viewer@example.test").await;
    let moderator = login(&app, "owner@example.test").await;
    let path = format!("/api/v1/rounds/{round}/comments");
    let note = json!({"body":"Before"});
    let post = async || {
        send_json(
            &app,
            Method::POST,
            &path,
            author.mutation_headers(),
            Some(&note),
        )
        .await
    };
    post()
        .await
        .assert_error(StatusCode::NOT_FOUND, "not_found");
    add_membership(&app.pool, project, viewer, "viewer", owner).await;
    let created = post().await;
    assert_eq!(created.status, StatusCode::OK, "{}", created.text);
    assert_eq!(created.body["target_id"], json!(round));
    let item = format!("/api/v1/comments/{}", created.body["id"].as_str().unwrap());
    let reply = json!({"parent_id":created.body["id"],"body":"Reply"});
    send_json(
        &app,
        Method::POST,
        &format!("/api/v1/runs/{run}/comments"),
        moderator.mutation_headers(),
        Some(&reply),
    )
    .await
    .assert_error(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
    let child = send_json(
        &app,
        Method::POST,
        &path,
        moderator.mutation_headers(),
        Some(&reply),
    )
    .await;
    assert_eq!(child.status, StatusCode::OK, "{}", child.text);
    assert_eq!(child.body["parent_id"], created.body["id"]);
    let links: (Uuid, Uuid, Uuid, Uuid, Option<Uuid>) = sqlx::query_as(
        "SELECT account_id,task_id,run_id,round_id,capture_id FROM notifications WHERE kind='comment_reply'",
    )
    .fetch_one(&app.pool)
    .await
    .unwrap();
    assert_eq!(links, (viewer, task, run, round, Some(capture)));
    let edit = json!({"body":"After"});
    let denied = send_json(
        &app,
        Method::PATCH,
        &item,
        moderator.mutation_headers(),
        Some(&edit),
    )
    .await;
    assert_eq!(denied.status, StatusCode::FORBIDDEN);
    let edited = send_json(
        &app,
        Method::PATCH,
        &item,
        author.mutation_headers(),
        Some(&edit),
    )
    .await;
    assert_eq!(edited.body["body"], "After");
    let deleted = send_json(
        &app,
        Method::DELETE,
        &item,
        moderator.mutation_headers(),
        None,
    )
    .await;
    assert_eq!(deleted.status, StatusCode::OK, "{}", deleted.text);
    let list = send_json(&app, Method::GET, &path, author.read_headers(), None).await;
    assert_eq!(list.status, StatusCode::OK, "{}", list.text);
    assert_eq!(list.body["items"][1]["deleted"], true);
    assert_eq!(list.body["items"][0]["parent_id"], created.body["id"]);
    let events: Vec<String> = sqlx::query_scalar(
        "SELECT type FROM events WHERE task_id=$1 AND run_id=$2 AND type LIKE 'comment.%'
         AND payload->>'target_id'=$3 ORDER BY seq",
    )
    .bind(task)
    .bind(run)
    .bind(round.to_string())
    .fetch_all(&app.pool)
    .await
    .unwrap();
    assert_eq!(
        events,
        [
            "comment.created",
            "comment.created",
            "comment.updated",
            "comment.deleted"
        ]
    );
    db.cleanup().await.unwrap();
}

#[tokio::test]
#[allow(clippy::too_many_lines)]
async fn concurrent_changes_do_not_publish_stale_writes_or_private_events() {
    let Some(db) = migrated_test_db_or_skip("comment_changes").await else {
        return;
    };
    let app = default_app(&db);
    let owner = seed_account(&app.pool, "owner@example.test", "owner").await;
    let project = seed_project(&app.pool, "comment-changes", owner).await;
    let task = create_task(
        &app.pool,
        project,
        owner,
        atrium_core::TaskKind::VisualTask,
        "Proof",
    )
    .await;
    let path = format!("/api/v1/tasks/{task}/comments");
    let member = seed_account(&app.pool, "member@example.test", "member").await;
    add_membership(&app.pool, project, member, "manager", owner).await;
    let user = login(&app, "member@example.test").await;
    let admin = login(&app, "owner@example.test").await;
    let note = json!({"body":"Root"});
    let root = send_json(
        &app,
        Method::POST,
        &path,
        user.mutation_headers(),
        Some(&note),
    )
    .await;
    assert_eq!(root.status, StatusCode::OK, "{}", root.text);
    let id: Uuid = serde_json::from_value(root.body["id"].clone()).unwrap();
    let reply = json!({"body":"Child","parent_id":id});
    let post = async || {
        send_json(
            &app,
            Method::POST,
            &path,
            admin.mutation_headers(),
            Some(&reply),
        )
        .await
    };
    let remove = async || {
        sqlx::query("DELETE FROM project_memberships WHERE account_id=$1 AND project_id=$2")
            .bind(member)
            .bind(project)
            .execute(&app.pool)
            .await
            .unwrap();
    };
    let child = during_write(&app.pool, "visual_comments", post(), remove()).await;
    let private: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM events WHERE type='notification.created' AND stream_id=$1",
    )
    .bind(format!("account:{member}"))
    .fetch_one(&app.pool)
    .await
    .unwrap();
    add_membership(&app.pool, project, member, "manager", owner).await;
    let item = format!("/api/v1/comments/{}", child.body["id"].as_str().unwrap());
    let moderation = during_write(
        &app.pool,
        "visual_comments",
        send_json(&app, Method::DELETE, &item, user.mutation_headers(), None),
        async {
            sqlx::query("UPDATE project_memberships SET role='viewer' WHERE account_id=$1")
                .bind(member)
                .execute(&app.pool)
                .await
                .unwrap();
        },
    )
    .await;
    let write = during_write(
        &app.pool,
        "visual_comments",
        send_json(
            &app,
            Method::POST,
            &path,
            user.mutation_headers(),
            Some(&note),
        ),
        remove(),
    )
    .await;
    let mut tx = app.pool.begin().await.unwrap();
    sqlx::query("SELECT id FROM visual_comments WHERE id=$1 FOR UPDATE")
        .bind(id)
        .fetch_one(tx.as_mut())
        .await
        .unwrap();
    let (late, ()) = tokio::join!(post(), async {
        wait_for_row_waiter(&mut tx, "reply to parent").await;
        sqlx::query("UPDATE visual_comments SET deleted=true,body='',deleted_at=now(),deleted_by=$2 WHERE id=$1")
            .bind(id).bind(owner).execute(tx.as_mut()).await.unwrap();
        tx.commit().await.unwrap();
    });
    assert_eq!(child.status, StatusCode::OK);
    assert_eq!(private, 0);
    assert_eq!(moderation.status, StatusCode::FORBIDDEN);
    write.assert_error(StatusCode::NOT_FOUND, "not_found");
    late.assert_error(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
    let counts: (i64, i64, i64, i64) = sqlx::query_as(
        "SELECT (SELECT count(*) FROM visual_comments WHERE NOT deleted),
                (SELECT count(*) FROM notifications WHERE kind='comment_reply'),
                (SELECT count(*) FROM events WHERE type LIKE 'comment.%'),
                (SELECT count(*) FROM audit_events WHERE action LIKE 'comment.%')",
    )
    .fetch_one(&app.pool)
    .await
    .unwrap();
    assert_eq!(counts, (1, 0, 2, 2));
    db.cleanup().await.unwrap();
}
