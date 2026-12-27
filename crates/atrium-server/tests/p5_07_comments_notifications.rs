//! P5-07 comments (plain text, XSS-safe, edit/delete moderation), transactional notifications
//! (own-only, unread counts, mark-read, dedupe, redaction, account events) and needs-attention
//! projection compared with the board snapshot.

#![allow(clippy::too_many_lines, clippy::similar_names)]

#[path = "p2_07_support/mod.rs"]
mod p2_07_support;
#[path = "p5_02_support/mod.rs"]
mod p5_support;
#[path = "support/mod.rs"]
mod support;

use atrium_contracts::capture::RoundArtifactKind;
use atrium_contracts::visual::NotificationKind;
use atrium_server::queue::{
    QueueActor, QueueService, RunTransitionInput, TaskReviewStateInput, TaskTransitionInput,
};
use atrium_server::visual::{
    NewNotification, ProofRoundArtifactInput, ProofRoundInput, create_notification_in_tx,
    create_proof_round,
};
use axum::http::{HeaderMap, Method, StatusCode, header};
use serde_json::json;
use sqlx::Row;
use time::OffsetDateTime;
use uuid::Uuid;

use p2_07_support::{
    add_membership, bearer_headers, create_pat, login, seed_account, seed_project, send_json,
};
use p5_support::*;
use support::db::migrated_test_db_or_skip;

async fn task_comment(
    app: &P5App,
    task_id: Uuid,
    headers: &HeaderMap,
    body: &str,
    parent_id: Option<Uuid>,
) -> p2_07_support::TestResponse {
    let mut payload = json!({"body": body});
    if let Some(parent_id) = parent_id {
        payload["parent_id"] = json!(parent_id.to_string());
    }
    let mut headers = headers.clone();
    headers
        .entry(header::CONTENT_TYPE)
        .or_insert_with(|| header::HeaderValue::from_static("application/json"));
    send_json(
        app,
        Method::POST,
        &format!("/api/v1/tasks/{task_id}/comments"),
        headers,
        Some(&payload),
    )
    .await
}

#[tokio::test]
async fn notifications_follow_current_membership_and_token_grants_including_bulk_read() {
    const BASE: &str = "/api/v1/me/notifications";
    let Some(db) = migrated_test_db_or_skip("notification_grants").await else {
        return;
    };
    let app = default_app(&db);
    let owner = seed_account(&app.pool, "owner@example.test", "owner").await;
    let reader = seed_account(&app.pool, "reader@example.test", "member").await;
    let project = seed_project(&app.pool, "included", owner).await;
    let other = seed_project(&app.pool, "excluded", owner).await;
    let left = seed_project(&app.pool, "former", owner).await;
    let deleted = seed_project(&app.pool, "removed", owner).await;
    let mut ids = Vec::new();
    for (name, id) in [
        ("Allowed", Some(project)),
        ("Other", Some(other)),
        ("Former", Some(left)),
        ("Removed", Some(deleted)),
        ("Personal", None),
    ] {
        if let Some(id) = id {
            add_membership(&app.pool, id, reader, "viewer", owner).await;
        }
        let mut tx = app.pool.begin().await.unwrap();
        let item = create_notification_in_tx(
            &mut tx,
            &NewNotification {
                account_id: reader,
                project_id: id,
                task_id: None,
                run_id: None,
                round_id: None,
                capture_id: None,
                kind: NotificationKind::NeedsAttention,
                title: name.into(),
                summary: String::new(),
                dedupe_key: None,
                now: OffsetDateTime::now_utc(),
            },
        )
        .await
        .unwrap()
        .unwrap();
        tx.commit().await.unwrap();
        ids.push(item.id.as_uuid());
    }
    let pat = create_pat(
        &app.pool,
        reader,
        &[project, left, deleted],
        &["task:read"],
        false,
        "scoped",
    )
    .await;
    let cookie = login(&app, "reader@example.test").await;
    sqlx::query("DELETE FROM project_memberships WHERE project_id=$1 AND account_id=$2")
        .bind(left)
        .bind(reader)
        .execute(&app.pool)
        .await
        .unwrap();
    sqlx::query("UPDATE projects SET deleted_at=now() WHERE id=$1")
        .bind(deleted)
        .execute(&app.pool)
        .await
        .unwrap();
    for (headers, allowed) in [
        (cookie.read_headers(), vec!["Personal", "Other", "Allowed"]),
        (bearer_headers(&pat), vec!["Personal", "Allowed"]),
    ] {
        let list = send_json(&app, Method::GET, BASE, headers.clone(), None).await;
        assert_eq!(list.status, StatusCode::OK);
        assert_eq!(
            list.body["items"]
                .as_array()
                .unwrap()
                .iter()
                .map(|row| row["title"].as_str().unwrap())
                .collect::<Vec<_>>(),
            allowed
        );
        let count = send_json(
            &app,
            Method::GET,
            &format!("{BASE}/unread-count"),
            headers,
            None,
        )
        .await;
        assert_eq!(count.body["unread_count"], allowed.len());
    }
    for id in &ids[1..4] {
        send_json(
            &app,
            Method::POST,
            &format!("{BASE}/{id}/read"),
            bearer_headers(&pat),
            None,
        )
        .await
        .assert_error(StatusCode::NOT_FOUND, "not_found");
    }
    let marked = send_json(
        &app,
        Method::POST,
        &format!("{BASE}/read-all"),
        bearer_headers(&pat),
        Some(&json!({})),
    )
    .await;
    assert_eq!(marked.body["marked_count"], 2, "{}", marked.text);
    let remaining: Vec<Uuid> = sqlx::query_scalar(
        "SELECT id FROM notifications WHERE read_at IS NULL ORDER BY created_at,id",
    )
    .fetch_all(&app.pool)
    .await
    .unwrap();
    assert_eq!(remaining, ids[1..4]);
    let rest = send_json(
        &app,
        Method::POST,
        &format!("{BASE}/read-all"),
        cookie.mutation_headers(),
        Some(&json!({})),
    )
    .await;
    assert_eq!(rest.body["marked_count"], 1);
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn notification_read_cannot_commit_after_session_or_membership_loss_while_waiting() {
    let Some(db) = migrated_test_db_or_skip("notification_read_race").await else {
        return;
    };
    let app = default_app(&db);
    let owner = seed_account(&app.pool, "owner@example.test", "owner").await;
    let reader = seed_account(&app.pool, "reader@example.test", "member").await;
    let project = seed_project(&app.pool, "included", owner).await;
    add_membership(&app.pool, project, reader, "member", owner).await;
    let id = Uuid::now_v7();
    sqlx::query("INSERT INTO notifications(id,account_id,project_id,kind,title) VALUES ($1,$2,$3,'system','private')")
        .bind(id).bind(reader).bind(project).execute(&app.pool).await.unwrap();
    for revoke in [true, false] {
        let headers = login(&app, "reader@example.test").await.mutation_headers();
        let path = format!("/api/v1/me/notifications/{id}/read");
        let result = support::db::during_write(&app.pool, "notifications",
            send_json(&app,Method::POST,&path,headers,None), async {
                if revoke {
                    sqlx::query("UPDATE sessions SET revoked_at=now() WHERE account_id=$1 AND revoked_at IS NULL")
                        .bind(reader).execute(&app.pool).await.unwrap();
                } else {
                    sqlx::query("DELETE FROM project_memberships WHERE project_id=$1 AND account_id=$2")
                        .bind(project).bind(reader).execute(&app.pool).await.unwrap();
                }
            }).await;
        if revoke {
            result.assert_error(StatusCode::UNAUTHORIZED, "session_expired");
        } else {
            result.assert_error(StatusCode::NOT_FOUND, "not_found");
        }
        let untouched: bool =
            sqlx::query_scalar("SELECT read_at IS NULL FROM notifications WHERE id=$1")
                .bind(id)
                .fetch_one(&app.pool)
                .await
                .unwrap();
        assert!(untouched);
    }
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn capture_round_and_comment_cursors_do_not_skip_submillisecond_records() {
    let Some(db) = migrated_test_db_or_skip("visual_cursor").await else {
        return;
    };
    init_default_visual_config();
    let start = OffsetDateTime::now_utc().replace_nanosecond(0).unwrap();
    let clock = std::sync::Arc::new(atrium_server::auth::ManualClock::new(start));
    let app = P5App {
        inner: p2_07_support::TestApp::with_clock(&db, 1_000_000, clock.clone()),
    };
    let reader = seed_account(&app.pool, "reader@example.test", "owner").await;
    let project = seed_project(&app.pool, "paging", reader).await;
    let task = create_task(
        &app.pool,
        project,
        reader,
        atrium_core::TaskKind::VisualTask,
        "Round history",
    )
    .await;
    let cookie = login(&app, "reader@example.test").await;
    let mut ids = Vec::new();
    for micros in [125, 625] {
        clock.set(start + time::Duration::microseconds(micros));
        let mut metadata = screenshot_metadata(40, 40, vec![]);
        metadata["task_id"] = json!(task);
        let capture = upload_capture(
            &app,
            project,
            &cookie.mutation_headers(),
            &metadata,
            Some(&png_bytes(40, 40, 0)),
            None,
            None,
            "screen.png",
            Some("image/png"),
        )
        .await;
        assert_eq!(capture.status, StatusCode::OK, "{}", capture.text);
        let comment = task_comment(&app, task, &cookie.mutation_headers(), "A note", None).await;
        assert_eq!(comment.status, StatusCode::OK, "{}", comment.text);
        ids.push([
            capture.body["capture"]["id"].clone(),
            capture.body["round"]["id"].clone(),
            comment.body["id"].clone(),
        ]);
    }
    let mut missing = Vec::new();
    for (i, base) in [
        format!("/api/v1/projects/{project}/captures"),
        format!("/api/v1/tasks/{task}/rounds"),
        format!("/api/v1/tasks/{task}/comments"),
    ]
    .into_iter()
    .enumerate()
    {
        let mut path = format!("{base}?limit=1");
        for expected in ids.iter().rev() {
            let page = send_json(&app, Method::GET, &path, cookie.read_headers(), None).await;
            assert_eq!(page.status, StatusCode::OK, "{}", page.text);
            let id = &page.body["items"][0]["id"];
            if id != &expected[i] || id.is_null() {
                missing.push(base);
                break;
            }
            if let Some(cursor) = page.body["next_cursor"].as_str() {
                path = format!("{base}?limit=1&cursor={cursor}");
            }
        }
    }
    assert!(missing.is_empty(), "missing history at {missing:?}");
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn notification_cursor_preserves_microseconds_within_one_display_millisecond() {
    let Some(db) = migrated_test_db_or_skip("notification_cursor").await else {
        return;
    };
    let app = default_app(&db);
    let reader = seed_account(&app.pool, "reader@example.test", "member").await;
    let cookie = login(&app, "reader@example.test").await;
    for (title, micros) in [("first", 799), ("second", 601), ("third", 300)] {
        sqlx::query("INSERT INTO notifications(id,account_id,kind,title,created_at)
            VALUES ($1,$2,'system',$3,timestamptz '2026-12-16 12:00:00+00' + $4 * interval '1 microsecond')")
            .bind(Uuid::now_v7()).bind(reader).bind(title).bind(f64::from(micros)).execute(&app.pool).await.unwrap();
    }
    let mut path = "/api/v1/me/notifications?limit=1".to_string();
    for title in ["first", "second", "third"] {
        let page = send_json(&app, Method::GET, &path, cookie.read_headers(), None).await;
        assert_eq!(page.status, StatusCode::OK, "{}", page.text);
        assert_eq!(page.body["items"][0]["title"], title);
        if title == "third" {
            assert_eq!(page.body["has_more"], false);
        } else {
            path = format!(
                "/api/v1/me/notifications?limit=1&cursor={}",
                page.body["next_cursor"].as_str().unwrap()
            );
        }
    }
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn comments_threads_edit_delete_and_notifications() {
    let Some(db) = migrated_test_db_or_skip("comments_threads_edit_delete_and_notifications").await
    else {
        return;
    };
    let app = default_app(&db);
    let owner = seed_account(&app.pool, "cm-owner@example.test", "owner").await;
    let project = seed_project(&app.pool, "p5-comments", owner).await;
    let manager = seed_account(&app.pool, "cm-manager@example.test", "member").await;
    let member = seed_account(&app.pool, "cm-member@example.test", "member").await;
    let viewer = seed_account(&app.pool, "cm-viewer@example.test", "member").await;
    let tester = seed_account(&app.pool, "cm-tester@example.test", "member").await;
    let _outsider = seed_account(&app.pool, "cm-outsider@example.test", "member").await;
    add_membership(&app.pool, project, manager, "manager", owner).await;
    add_membership(&app.pool, project, member, "member", owner).await;
    add_membership(&app.pool, project, viewer, "viewer", owner).await;
    add_membership(&app.pool, project, tester, "tester", owner).await;
    let owner_session = login(&app, "cm-owner@example.test").await;
    let manager_session = login(&app, "cm-manager@example.test").await;
    let member_session = login(&app, "cm-member@example.test").await;
    let viewer_session = login(&app, "cm-viewer@example.test").await;
    let tester_session = login(&app, "cm-tester@example.test").await;
    let outsider_session = login(&app, "cm-outsider@example.test").await;
    let secret = "atr_pat_TEST_0123456789abcdefghijklmnopqrstuvwxyz";

    let task_id = create_task(
        &app.pool,
        project,
        owner,
        atrium_core::TaskKind::VisualTask,
        "Comment task",
    )
    .await;

    // Viewer submits a plain-text comment with XSS payload + fake secret.
    let xss = format!("Hello <script>alert(1)</script> token={secret} <b>bold</b>");
    let created = task_comment(
        &app,
        task_id,
        &viewer_session.mutation_headers(),
        &xss,
        None,
    )
    .await;
    assert_eq!(created.status, StatusCode::OK, "{}", created.text);
    let comment_id = created.body["id"].as_str().unwrap().to_owned();
    assert_eq!(created.body["target_kind"], "task");
    assert_eq!(created.body["target_id"], task_id.to_string());
    assert_eq!(created.body["deleted"], false);
    let stored_body = created.body["body"].as_str().expect("body");
    assert!(stored_body.contains("<script>alert(1)</script>"));
    assert!(stored_body.contains("[REDACTED]"));
    assert!(!stored_body.contains(secret));
    assert_eq!(created.body["author_account_id"], viewer.to_string());
    assert_eq!(created.body["revision"], 1);
    let db_body: String = sqlx::query_scalar("SELECT body FROM visual_comments WHERE id = $1")
        .bind(Uuid::parse_str(&comment_id).unwrap())
        .fetch_one(&app.pool)
        .await
        .unwrap();
    assert_eq!(db_body, stored_body);

    // Tester and viewer can comment; empty body rejected; too-long body rejected.
    let tester_comment = task_comment(
        &app,
        task_id,
        &tester_session.mutation_headers(),
        "Tester note",
        None,
    )
    .await;
    assert_eq!(
        tester_comment.status,
        StatusCode::OK,
        "{}",
        tester_comment.text
    );
    let empty = task_comment(
        &app,
        task_id,
        &viewer_session.mutation_headers(),
        "   ",
        None,
    )
    .await;
    empty.assert_error(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
    let too_long = "x".repeat(4001);
    let too_long = task_comment(
        &app,
        task_id,
        &viewer_session.mutation_headers(),
        &too_long,
        None,
    )
    .await;
    too_long.assert_error(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
    // Outsider -> 404; no CSRF on cookie mutation -> 403 csrf_failed.
    let outsider = task_comment(
        &app,
        task_id,
        &outsider_session.mutation_headers(),
        "Outsider",
        None,
    )
    .await;
    outsider.assert_error(StatusCode::NOT_FOUND, "not_found");
    let no_csrf = task_comment(
        &app,
        task_id,
        &viewer_session.read_headers(),
        "No CSRF",
        None,
    )
    .await;
    no_csrf.assert_error(StatusCode::FORBIDDEN, "csrf_failed");

    // Member replies to viewer's comment -> notification for viewer, thread parent link.
    let reply = task_comment(
        &app,
        task_id,
        &member_session.mutation_headers(),
        "I am fixing this now",
        Some(Uuid::parse_str(&comment_id).unwrap()),
    )
    .await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.text);
    assert_eq!(reply.body["parent_id"], comment_id);
    let reply_id = reply.body["id"].as_str().unwrap().to_owned();
    let notifications = sqlx::query(
        "SELECT id, kind, title, summary, payload::text AS payload, read_at FROM notifications WHERE account_id = $1 ORDER BY created_at",
    )
    .bind(viewer)
    .fetch_all(&app.pool)
    .await
    .expect("notifications");
    assert_eq!(notifications.len(), 1);
    let notification_id: Uuid = notifications[0].try_get("id").unwrap();
    assert_eq!(
        notifications[0].try_get::<String, _>("kind").unwrap(),
        "comment_reply"
    );
    let payload: String = notifications[0].try_get("payload").unwrap();
    assert!(!payload.contains(secret));
    assert!(
        !notifications[0]
            .try_get::<String, _>("summary")
            .unwrap()
            .contains(secret)
    );
    let account_events = sqlx::query(
        "SELECT stream_id, project_id, payload::text AS payload FROM events WHERE type = 'notification.created' ORDER BY seq",
    )
    .fetch_all(&app.pool)
    .await
    .unwrap();
    assert_eq!(account_events.len(), 1);
    assert_eq!(
        account_events[0].try_get::<String, _>("stream_id").unwrap(),
        format!("account:{viewer}")
    );
    assert!(
        account_events[0]
            .try_get::<Option<Uuid>, _>("project_id")
            .unwrap()
            .is_none()
    );
    assert!(
        !account_events[0]
            .try_get::<String, _>("payload")
            .unwrap()
            .contains("I am fixing")
    );
    let event_texts = event_texts_for_project(&app.pool, project).await;
    assert_no_secret_in_texts(&event_texts, secret);
    let audit_texts = audit_metadata_texts(&app.pool, project).await;
    assert_no_secret_in_texts(&audit_texts, secret);

    // Reply to deleted/invalid parent rejected; comment on capture/round/run targets works.
    let shot = png_bytes(320, 200, 0);
    let capture_upload = upload_capture(
        &app,
        project,
        &member_session.mutation_headers(),
        &screenshot_metadata(320, 200, vec![]),
        Some(&shot),
        None,
        None,
        "comment.png",
        Some("image/png"),
    )
    .await;
    assert_eq!(
        capture_upload.status,
        StatusCode::OK,
        "{}",
        capture_upload.text
    );
    let capture_id = capture_upload.body["capture"]["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let round_id = capture_upload.body["round"]["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let capture_comment = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/captures/{capture_id}/comments"),
        viewer_session.mutation_headers(),
        Some(&json!({"body": "Capture comment"})),
    )
    .await;
    assert_eq!(
        capture_comment.status,
        StatusCode::OK,
        "{}",
        capture_comment.text
    );
    assert_eq!(capture_comment.body["target_kind"], "capture");
    let round_comment = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/rounds/{round_id}/comments"),
        viewer_session.mutation_headers(),
        Some(&json!({"body": "Round comment"})),
    )
    .await;
    assert_eq!(
        round_comment.status,
        StatusCode::OK,
        "{}",
        round_comment.text
    );
    assert_eq!(round_comment.body["target_kind"], "round");

    // Run target comment.
    let run_task = create_task(
        &app.pool,
        project,
        owner,
        atrium_core::TaskKind::VisualTask,
        "Run comment task",
    )
    .await;
    queue_task(&app.pool, run_task, owner).await;
    let worker = seed_worker(&app.pool, "cm-worker").await;
    let claimed = claim_task(&app.pool, project, worker).await;
    let run_id = claimed.run.expect("run").id;
    let run_comment = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/runs/{run_id}/comments"),
        viewer_session.mutation_headers(),
        Some(&json!({"body": "Run comment"})),
    )
    .await;
    assert_eq!(run_comment.status, StatusCode::OK, "{}", run_comment.text);
    assert_eq!(run_comment.body["target_kind"], "run");

    let wrong_parent = task_comment(
        &app,
        task_id,
        &member_session.mutation_headers(),
        "Bad parent",
        Some(Uuid::parse_str(capture_comment.body["id"].as_str().unwrap()).unwrap()),
    )
    .await;
    wrong_parent.assert_error(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");

    // Edit own comment; author-only edit; manager moderation delete; deleted tombstones hidden.
    let edited = send_json(
        &app,
        Method::PATCH,
        &format!("/api/v1/comments/{comment_id}"),
        viewer_session.mutation_headers(),
        Some(&json!({"body": format!("Edited body token={secret}")})),
    )
    .await;
    assert_eq!(edited.status, StatusCode::OK, "{}", edited.text);
    assert_eq!(edited.body["revision"], 2);
    assert!(edited.body["edited_at"].is_string());
    assert!(edited.body["body"].as_str().unwrap().contains("[REDACTED]"));
    assert!(!edited.body["body"].as_str().unwrap().contains(secret));
    let other_edit = send_json(
        &app,
        Method::PATCH,
        &format!("/api/v1/comments/{comment_id}"),
        member_session.mutation_headers(),
        Some(&json!({"body": "Not my comment"})),
    )
    .await;
    other_edit.assert_error(StatusCode::FORBIDDEN, "forbidden");
    let manager_edit = send_json(
        &app,
        Method::PATCH,
        &format!("/api/v1/comments/{comment_id}"),
        manager_session.mutation_headers(),
        Some(&json!({"body": "Manager edits own"})),
    )
    .await;
    manager_edit.assert_error(StatusCode::FORBIDDEN, "forbidden");
    let manager_delete = send_json(
        &app,
        Method::DELETE,
        &format!("/api/v1/comments/{comment_id}"),
        manager_session.mutation_headers(),
        None,
    )
    .await;
    assert_eq!(
        manager_delete.status,
        StatusCode::OK,
        "{}",
        manager_delete.text
    );
    assert_eq!(manager_delete.body["deleted"], true);
    assert!(manager_delete.body.get("body").is_none());
    let deleted_db: (bool, String) =
        sqlx::query_as("SELECT deleted, body FROM visual_comments WHERE id = $1")
            .bind(Uuid::parse_str(&comment_id).unwrap())
            .fetch_one(&app.pool)
            .await
            .unwrap();
    assert!(deleted_db.0);
    assert_eq!(deleted_db.1, "");
    let edit_deleted = send_json(
        &app,
        Method::PATCH,
        &format!("/api/v1/comments/{comment_id}"),
        viewer_session.mutation_headers(),
        Some(&json!({"body": "Edit deleted"})),
    )
    .await;
    edit_deleted.assert_error(StatusCode::CONFLICT, "conflict");
    let delete_again = send_json(
        &app,
        Method::DELETE,
        &format!("/api/v1/comments/{comment_id}"),
        viewer_session.mutation_headers(),
        None,
    )
    .await;
    assert_eq!(delete_again.status, StatusCode::OK, "{}", delete_again.text);
    assert_eq!(delete_again.body["deleted"], true);
    let reply_deleted_parent = task_comment(
        &app,
        task_id,
        &member_session.mutation_headers(),
        "Reply to deleted",
        Some(Uuid::parse_str(&comment_id).unwrap()),
    )
    .await;
    reply_deleted_parent.assert_error(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
    let member_comment = task_comment(
        &app,
        task_id,
        &member_session.mutation_headers(),
        "Member comment",
        None,
    )
    .await;
    let member_comment_id = member_comment.body["id"].as_str().unwrap().to_owned();
    let viewer_delete_other = send_json(
        &app,
        Method::DELETE,
        &format!("/api/v1/comments/{member_comment_id}"),
        viewer_session.mutation_headers(),
        None,
    )
    .await;
    viewer_delete_other.assert_error(StatusCode::FORBIDDEN, "forbidden");
    let list = send_json(
        &app,
        Method::GET,
        &format!("/api/v1/tasks/{task_id}/comments?limit=50"),
        viewer_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(list.status, StatusCode::OK, "{}", list.text);
    let items = list.body["items"].as_array().unwrap();
    assert!(items.iter().any(|item| item["id"] == comment_id
        && item["deleted"] == true
        && item.get("body").is_none()));
    assert!(items.iter().any(|item| item["id"] == reply_id));

    // Notifications: own-only list/unread/mark-read/mark-all; admin cannot read others.
    let viewer_notifications = send_json(
        &app,
        Method::GET,
        "/api/v1/me/notifications",
        viewer_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(
        viewer_notifications.status,
        StatusCode::OK,
        "{}",
        viewer_notifications.text
    );
    assert_eq!(
        viewer_notifications.body["items"].as_array().unwrap().len(),
        1
    );
    let owner_notifications = send_json(
        &app,
        Method::GET,
        "/api/v1/me/notifications",
        owner_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(
        owner_notifications.status,
        StatusCode::OK,
        "{}",
        owner_notifications.text
    );
    assert_eq!(
        owner_notifications.body["items"].as_array().unwrap().len(),
        0
    );
    let unread = send_json(
        &app,
        Method::GET,
        "/api/v1/me/notifications/unread-count",
        viewer_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(unread.status, StatusCode::OK, "{}", unread.text);
    assert_eq!(unread.body["unread_count"], 1);
    // Admin/owner cannot mark viewer's notification read -> 404.
    let owner_mark = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/me/notifications/{notification_id}/read"),
        owner_session.mutation_headers(),
        None,
    )
    .await;
    owner_mark.assert_error(StatusCode::NOT_FOUND, "not_found");
    // CSRF required on cookie mutation.
    let no_csrf_mark = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/me/notifications/{notification_id}/read"),
        viewer_session.read_headers(),
        None,
    )
    .await;
    no_csrf_mark.assert_error(StatusCode::FORBIDDEN, "csrf_failed");
    let marked = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/me/notifications/{notification_id}/read"),
        viewer_session.mutation_headers(),
        None,
    )
    .await;
    assert_eq!(marked.status, StatusCode::OK, "{}", marked.text);
    assert!(marked.body["notification"]["read_at"].is_string());
    let marked_again = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/me/notifications/{notification_id}/read"),
        viewer_session.mutation_headers(),
        None,
    )
    .await;
    assert_eq!(
        marked_again.body["notification"]["read_at"],
        marked.body["notification"]["read_at"]
    );
    let unread = send_json(
        &app,
        Method::GET,
        "/api/v1/me/notifications/unread-count",
        viewer_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(unread.body["unread_count"], 0);
    let unread_only = send_json(
        &app,
        Method::GET,
        "/api/v1/me/notifications?unread_only=true",
        viewer_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(unread_only.body["items"].as_array().unwrap().len(), 0);

    // Tester reply to member comment -> notification for member; mark-all-read clears it.
    let reply2 = task_comment(
        &app,
        task_id,
        &tester_session.mutation_headers(),
        "Second reply",
        Some(Uuid::parse_str(&member_comment_id).unwrap()),
    )
    .await;
    assert_eq!(reply2.status, StatusCode::OK, "{}", reply2.text);
    let member_unread = send_json(
        &app,
        Method::GET,
        "/api/v1/me/notifications/unread-count",
        member_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(member_unread.body["unread_count"], 1);
    let read_all = send_json(
        &app,
        Method::POST,
        "/api/v1/me/notifications/read-all",
        member_session.mutation_headers(),
        Some(&json!({})),
    )
    .await;
    assert_eq!(read_all.status, StatusCode::OK, "{}", read_all.text);
    assert_eq!(read_all.body["marked_count"], 1);
    let member_unread = send_json(
        &app,
        Method::GET,
        "/api/v1/me/notifications/unread-count",
        member_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(member_unread.body["unread_count"], 0);

    // Service-level notification dedupe + redaction + read-only PAT denial.
    let dedupe_key = format!("test-dedupe-{}", Uuid::now_v7());
    let mut tx = app.pool.begin().await.unwrap();
    let first = create_notification_in_tx(
        &mut tx,
        &NewNotification {
            account_id: owner,
            project_id: Some(project),
            task_id: Some(task_id),
            run_id: None,
            round_id: None,
            capture_id: None,
            kind: NotificationKind::NeedsAttention,
            title: format!("Needs attention token={secret}"),
            summary: format!("Summary {secret}"),
            dedupe_key: Some(dedupe_key.clone()),
            now: OffsetDateTime::now_utc(),
        },
    )
    .await
    .unwrap();
    let second = create_notification_in_tx(
        &mut tx,
        &NewNotification {
            account_id: owner,
            project_id: Some(project),
            task_id: Some(task_id),
            run_id: None,
            round_id: None,
            capture_id: None,
            kind: NotificationKind::NeedsAttention,
            title: "Duplicate".to_owned(),
            summary: "Duplicate".to_owned(),
            dedupe_key: Some(dedupe_key),
            now: OffsetDateTime::now_utc(),
        },
    )
    .await
    .unwrap();
    tx.commit().await.unwrap();
    assert!(first.is_some());
    assert!(second.is_none());
    let stored: (String, String) = sqlx::query_as(
        "SELECT title, summary FROM notifications WHERE account_id = $1 AND kind = 'needs_attention'",
    )
    .bind(owner)
    .fetch_one(&app.pool)
    .await
    .unwrap();
    assert!(!stored.0.contains(secret));
    assert!(!stored.1.contains(secret));
    assert!(stored.0.contains("[REDACTED]"));
    let owner_notifications = send_json(
        &app,
        Method::GET,
        "/api/v1/me/notifications",
        owner_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(
        owner_notifications.body["items"].as_array().unwrap().len(),
        1
    );
    let read_only_pat = create_pat(
        &app.pool,
        viewer,
        &[project],
        &["task:read", "capture:read"],
        true,
        "notification ro PAT",
    )
    .await;
    let ro_list = send_json(
        &app,
        Method::GET,
        "/api/v1/me/notifications",
        bearer_headers(&read_only_pat),
        None,
    )
    .await;
    assert_eq!(ro_list.status, StatusCode::OK, "{}", ro_list.text);
    let ro_mark = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/me/notifications/{notification_id}/read"),
        bearer_headers(&read_only_pat),
        None,
    )
    .await;
    ro_mark.assert_error(StatusCode::FORBIDDEN, "insufficient_scope");
    let worker_token = create_agent_token(&app.pool, owner, &[project]).await;
    let agent_notifications = send_json(
        &app,
        Method::GET,
        "/api/v1/me/notifications",
        bearer_headers(&worker_token),
        None,
    )
    .await;
    agent_notifications.assert_error(StatusCode::FORBIDDEN, "insufficient_scope");

    // Archived project: comment mutations 409, reads allowed.
    let archived_project = seed_project(&app.pool, "p5-comments-archived", owner).await;
    add_membership(&app.pool, archived_project, viewer, "viewer", owner).await;
    let archived_task = create_task(
        &app.pool,
        archived_project,
        owner,
        atrium_core::TaskKind::VisualTask,
        "Archived comment task",
    )
    .await;
    sqlx::query("UPDATE projects SET status = 'archived', archived_at = now() WHERE id = $1")
        .bind(archived_project)
        .execute(&app.pool)
        .await
        .unwrap();
    let archived_comment = task_comment(
        &app,
        archived_task,
        &viewer_session.mutation_headers(),
        "Archived comment",
        None,
    )
    .await;
    archived_comment.assert_error(StatusCode::CONFLICT, "conflict");
    let archived_list = send_json(
        &app,
        Method::GET,
        &format!("/api/v1/tasks/{archived_task}/comments"),
        viewer_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(
        archived_list.status,
        StatusCode::OK,
        "{}",
        archived_list.text
    );
    db.cleanup().await.expect("cleanup");
}

#[tokio::test]
async fn needs_attention_matches_board_snapshot_and_redacts_details() {
    let Some(db) =
        migrated_test_db_or_skip("needs_attention_matches_board_snapshot_and_redacts_details")
            .await
    else {
        return;
    };
    let app = default_app(&db);
    let owner = seed_account(&app.pool, "na-owner@example.test", "owner").await;
    let project = seed_project(&app.pool, "p5-attention", owner).await;
    let member = seed_account(&app.pool, "na-member@example.test", "member").await;
    let viewer = seed_account(&app.pool, "na-viewer@example.test", "member").await;
    let outsider = seed_account(&app.pool, "na-outsider@example.test", "member").await;
    add_membership(&app.pool, project, member, "member", owner).await;
    add_membership(&app.pool, project, viewer, "viewer", owner).await;
    let owner_session = login(&app, "na-owner@example.test").await;
    let member_session = login(&app, "na-member@example.test").await;
    let outsider_session = login(&app, "na-outsider@example.test").await;
    let secret = "atr_pat_TEST_0123456789abcdefghijklmnopqrstuvwxyz";
    let service = QueueService::new(app.pool.clone());
    let now = OffsetDateTime::now_utc();

    // Blocked task (Ready -> Blocked via core transition).
    let blocked_task = create_task(
        &app.pool,
        project,
        owner,
        atrium_core::TaskKind::VisualTask,
        "Blocked task",
    )
    .await;
    queue_task(&app.pool, blocked_task, owner).await;
    service
        .transition_task(&TaskTransitionInput {
            task_id: blocked_task,
            expected_status: None,
            expected_revision: None,
            to: atrium_core::TaskStatus::Blocked,
            reason: Some(format!("blocked reason token={secret}")),
            attempt_budget: None,
            actor: QueueActor::User(owner),
            now,
        })
        .await
        .expect("block task");

    // Review task (Ready -> Running -> Review) -> AwaitingHumanReview.
    let review_task = create_task(
        &app.pool,
        project,
        owner,
        atrium_core::TaskKind::VisualTask,
        "Review task",
    )
    .await;
    queue_task(&app.pool, review_task, owner).await;
    service
        .transition_task(&TaskTransitionInput {
            task_id: review_task,
            expected_status: None,
            expected_revision: None,
            to: atrium_core::TaskStatus::Running,
            reason: None,
            attempt_budget: None,
            actor: QueueActor::User(owner),
            now,
        })
        .await
        .unwrap();
    service
        .transition_task(&TaskTransitionInput {
            task_id: review_task,
            expected_status: None,
            expected_revision: None,
            to: atrium_core::TaskStatus::Review,
            reason: None,
            attempt_budget: None,
            actor: QueueActor::User(owner),
            now,
        })
        .await
        .unwrap();

    // DesignStudy task in review -> DesignDecisionPending.
    let design_task = create_task(
        &app.pool,
        project,
        owner,
        atrium_core::TaskKind::DesignStudy,
        "Design task",
    )
    .await;
    queue_task(&app.pool, design_task, owner).await;
    service
        .transition_task(&TaskTransitionInput {
            task_id: design_task,
            expected_status: None,
            expected_revision: None,
            to: atrium_core::TaskStatus::Running,
            reason: None,
            attempt_budget: None,
            actor: QueueActor::User(owner),
            now,
        })
        .await
        .unwrap();
    service
        .transition_task(&TaskTransitionInput {
            task_id: design_task,
            expected_status: None,
            expected_revision: None,
            to: atrium_core::TaskStatus::Review,
            reason: None,
            attempt_budget: None,
            actor: QueueActor::User(owner),
            now,
        })
        .await
        .unwrap();

    // Repeated feedback signature task.
    let streak_task = create_task(
        &app.pool,
        project,
        owner,
        atrium_core::TaskKind::VisualTask,
        "Streak task",
    )
    .await;
    service
        .update_task_review_state(&TaskReviewStateInput {
            task_id: streak_task,
            expected_revision: None,
            last_feedback_signature: Some(Some("sig-repeat".to_owned())),
            same_signature_streak: Some(2),
            needs_attention_reason: Some(None),
            branch_name: Some(None),
            retry_guidance: Some(None),
            actor: QueueActor::User(owner),
            now,
        })
        .await
        .unwrap();

    // Exhausted attempts task (fixture update for counter).
    let exhausted_task = create_task(
        &app.pool,
        project,
        owner,
        atrium_core::TaskKind::VisualTask,
        "Exhausted task",
    )
    .await;
    sqlx::query("UPDATE tasks SET attempts_used = max_attempts WHERE id = $1")
        .bind(exhausted_task)
        .execute(&app.pool)
        .await
        .unwrap();

    // A running task on its final allowed attempt is still actively executing; it must not be
    // projected as "Attempts exhausted" until it actually blocks.
    let running_last_attempt_task = create_task(
        &app.pool,
        project,
        owner,
        atrium_core::TaskKind::VisualTask,
        "Running last attempt task",
    )
    .await;
    sqlx::query("UPDATE tasks SET status = 'running', attempts_used = max_attempts WHERE id = $1")
        .bind(running_last_attempt_task)
        .execute(&app.pool)
        .await
        .unwrap();

    // Configuration failure task: queue + claim + run failed with configuration_failed.
    let config_task = create_task(
        &app.pool,
        project,
        owner,
        atrium_core::TaskKind::VisualTask,
        "Config task",
    )
    .await;
    queue_task(&app.pool, config_task, owner).await;
    let worker = seed_worker(&app.pool, "na-worker").await;
    let claimed = claim_task(&app.pool, project, worker).await;
    let run_id = claimed.run.expect("run").id;
    service
        .transition_run(&RunTransitionInput {
            run_id,
            expected_status: None,
            expected_revision: None,
            to: atrium_core::RunStatus::Failed,
            failure_reason: Some(atrium_core::FailureReason::ConfigurationFailed),
            failure_feedback: None,
            failure_message: None,
            actor: QueueActor::User(owner),
            now: OffsetDateTime::now_utc() + time::Duration::seconds(5),
        })
        .await
        .unwrap();

    // Proof-ready task: claim run, attach intake capture, create proof round without confirmation.
    let proof_task = create_task(
        &app.pool,
        project,
        owner,
        atrium_core::TaskKind::VisualTask,
        "Proof ready task",
    )
    .await;
    queue_task(&app.pool, proof_task, owner).await;
    let proof_worker = seed_worker(&app.pool, "na-worker-2").await;
    let proof_claimed = claim_task(&app.pool, project, proof_worker).await;
    let proof_run_id = proof_claimed.run.expect("proof run").id;
    let shot = png_bytes(320, 200, 0);
    let mut meta = screenshot_metadata(320, 200, vec![]);
    meta["task_id"] = json!(proof_task.to_string());
    let capture = upload_capture(
        &app,
        project,
        &owner_session.mutation_headers(),
        &meta,
        Some(&shot),
        None,
        None,
        "na.png",
        Some("image/png"),
    )
    .await;
    assert_eq!(capture.status, StatusCode::OK, "{}", capture.text);
    let (proof_artifact_id, _, _) = seed_artifact_for_proof(
        &app,
        project,
        Some(proof_task),
        owner,
        &png_bytes(320, 200, 2),
    )
    .await;
    let proof_round = create_proof_round(
        &app.pool,
        &ProofRoundInput {
            project_id: project,
            task_id: proof_task,
            run_id: proof_run_id,
            capture_id: Uuid::parse_str(capture.body["capture"]["id"].as_str().unwrap()).unwrap(),
            actor_kind: "worker".to_owned(),
            actor_id: proof_worker.to_string(),
            created_by_account_id: None,
            summary: Some("Proof".to_owned()),
            source_client: Some("worker".to_owned()),
            artifacts: vec![ProofRoundArtifactInput {
                kind: RoundArtifactKind::Screenshot,
                artifact_id: proof_artifact_id,
            }],
        },
        now,
    )
    .await
    .unwrap();

    // Regression fixtures: finished work with exhausted attempts and stale feedback history, plus
    // a soft-deleted blocked task. Neither belongs in the active needs-attention projection.
    let done_task = create_task(
        &app.pool,
        project,
        owner,
        atrium_core::TaskKind::VisualTask,
        "Done task with exhausted attempts",
    )
    .await;
    sqlx::query(
        "UPDATE tasks SET status = 'done', attempts_used = max_attempts, \
         last_feedback_signature = 'sig-done', same_signature_streak = 2 WHERE id = $1",
    )
    .bind(done_task)
    .execute(&app.pool)
    .await
    .unwrap();
    let deleted_task = create_task(
        &app.pool,
        project,
        owner,
        atrium_core::TaskKind::VisualTask,
        "Deleted blocked task",
    )
    .await;
    sqlx::query(
        "UPDATE tasks SET status = 'blocked', needs_attention_reason = 'infrastructure_exhausted', \
         deleted_at = now() WHERE id = $1",
    )
    .bind(deleted_task)
    .execute(&app.pool)
    .await
    .unwrap();

    let attention = send_json(
        &app,
        Method::GET,
        &format!("/api/v1/projects/{project}/needs-attention"),
        member_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(attention.status, StatusCode::OK, "{}", attention.text);
    let items = attention.body["items"].as_array().unwrap();
    assert!(
        !items
            .iter()
            .any(|item| item["task_id"] == done_task.to_string()),
        "done tasks must not need attention"
    );
    assert!(
        !items
            .iter()
            .any(|item| item["task_id"] == deleted_task.to_string()),
        "soft-deleted tasks must not need attention"
    );
    let reason_for = |task: &str, reason: &str| -> bool {
        items.iter().any(|item| {
            item["task_id"] == task
                && item["reasons"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .any(|value| value == reason)
        })
    };
    assert!(reason_for(&blocked_task.to_string(), "blocked"));
    assert!(!reason_for(
        &blocked_task.to_string(),
        "repeated_failure_signature"
    ));
    assert!(reason_for(
        &review_task.to_string(),
        "awaiting_human_review"
    ));
    // Legacy DesignStudy tasks are hidden from the needs-attention task projection.
    assert!(!reason_for(
        &design_task.to_string(),
        "design_decision_pending"
    ));
    assert!(reason_for(
        &streak_task.to_string(),
        "repeated_failure_signature"
    ));
    assert!(reason_for(
        &exhausted_task.to_string(),
        "attempts_exhausted"
    ));
    assert!(
        !reason_for(&running_last_attempt_task.to_string(), "attempts_exhausted"),
        "running task on its last attempt must not be marked exhausted"
    );
    assert!(reason_for(
        &config_task.to_string(),
        "configuration_failure"
    ));
    assert!(reason_for(&proof_task.to_string(), "proof_ready"));
    // Blocked detail redacts the secret.
    let blocked_item = items
        .iter()
        .find(|item| item["task_id"] == blocked_task.to_string())
        .unwrap();
    let detail = blocked_item["detail"].as_str().unwrap_or("");
    assert!(!detail.contains(secret));
    assert!(detail.contains("[REDACTED]"));
    let event_texts = event_texts_for_project(&app.pool, project).await;
    assert_no_secret_in_texts(&event_texts, secret);
    let audit_texts = audit_metadata_texts(&app.pool, project).await;
    assert_no_secret_in_texts(&audit_texts, secret);

    // Counts per reason match items in the same snapshot.
    let counts = attention.body["counts"].as_array().unwrap();
    for count in counts {
        let reason = count["reason"].as_str().unwrap();
        let expected = items
            .iter()
            .filter(|item| {
                item["reasons"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .any(|value| value == reason)
            })
            .count();
        assert_eq!(
            usize::try_from(count["count"].as_u64().unwrap()).unwrap(),
            expected,
            "{reason}"
        );
    }
    assert_eq!(
        usize::try_from(attention.body["total"].as_u64().unwrap()).unwrap(),
        items.len()
    );

    // Compare blocked/review task IDs with the board API snapshot.
    let board = send_json(
        &app,
        Method::GET,
        &format!("/api/v1/projects/{project}/board?limit=200&include_cancelled=true"),
        member_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(board.status, StatusCode::OK, "{}", board.text);
    let board_blocked: Vec<String> = board.body["items"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|card| card["status"] == "blocked")
        .map(|card| card["id"].as_str().unwrap().to_owned())
        .collect();
    let attention_blocked: Vec<String> = items
        .iter()
        .filter(|item| {
            item["reasons"]
                .as_array()
                .unwrap()
                .iter()
                .any(|value| value == "blocked")
        })
        .map(|item| item["task_id"].as_str().unwrap().to_owned())
        .collect();
    let mut board_blocked_sorted = board_blocked.clone();
    board_blocked_sorted.sort();
    let mut attention_blocked_sorted = attention_blocked.clone();
    attention_blocked_sorted.sort();
    assert_eq!(board_blocked_sorted, attention_blocked_sorted);
    let board_review: Vec<String> = board.body["items"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|card| card["status"] == "review")
        .map(|card| card["id"].as_str().unwrap().to_owned())
        .collect();
    let attention_review: Vec<String> =
        items
            .iter()
            .filter(|item| {
                item["reasons"].as_array().unwrap().iter().any(|value| {
                    value == "awaiting_human_review" || value == "design_decision_pending"
                })
            })
            .map(|item| item["task_id"].as_str().unwrap().to_owned())
            .collect();
    let mut board_review_sorted = board_review.clone();
    board_review_sorted.sort();
    let mut attention_review_sorted = attention_review.clone();
    attention_review_sorted.sort();
    assert_eq!(board_review_sorted, attention_review_sorted);

    // Confirming proof removes ProofReady reason.
    let confirm = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/tasks/{proof_task}/confirm"),
        owner_session.mutation_headers(),
        Some(&json!({"round_id": proof_round.round.id.to_string()})),
    )
    .await;
    assert_eq!(confirm.status, StatusCode::OK, "{}", confirm.text);
    let attention_after = send_json(
        &app,
        Method::GET,
        &format!("/api/v1/projects/{project}/needs-attention"),
        member_session.read_headers(),
        None,
    )
    .await;
    assert!(
        !attention_after.body["items"]
            .as_array()
            .unwrap()
            .iter()
            .any(|item| item["task_id"] == proof_task.to_string()
                && item["reasons"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .any(|value| value == "proof_ready"))
    );

    // Auth: outsider 404; viewer allowed; agent token denied; PAT task:read allowed.
    let outsider_response = send_json(
        &app,
        Method::GET,
        &format!("/api/v1/projects/{project}/needs-attention"),
        outsider_session.read_headers(),
        None,
    )
    .await;
    outsider_response.assert_error(StatusCode::NOT_FOUND, "not_found");
    let viewer_response = send_json(
        &app,
        Method::GET,
        &format!("/api/v1/projects/{project}/needs-attention"),
        login(&app, "na-viewer@example.test").await.read_headers(),
        None,
    )
    .await;
    assert_eq!(viewer_response.status, StatusCode::OK);
    let task_read_pat = create_pat(
        &app.pool,
        viewer,
        &[project],
        &["task:read"],
        false,
        "attention task read PAT",
    )
    .await;
    let pat_response = send_json(
        &app,
        Method::GET,
        &format!("/api/v1/projects/{project}/needs-attention"),
        bearer_headers(&task_read_pat),
        None,
    )
    .await;
    assert_eq!(pat_response.status, StatusCode::OK, "{}", pat_response.text);
    let worker_token = create_agent_token(&app.pool, owner, &[project]).await;
    let agent_response = send_json(
        &app,
        Method::GET,
        &format!("/api/v1/projects/{project}/needs-attention"),
        bearer_headers(&worker_token),
        None,
    )
    .await;
    agent_response.assert_error(StatusCode::FORBIDDEN, "insufficient_scope");
    let _ = (member, viewer, outsider);
    db.cleanup().await.expect("cleanup");
}
