//! Persisted results of the two-account side-panel discussion on the attached receipt.

use super::{Fixture, SCOPES, add_membership, count_rows, create_pat, seed_account};
use serde_json::{Value, json};
use sqlx::Row;
use uuid::Uuid;

pub(super) async fn tester(fixture: &Fixture) -> String {
    let pool = &fixture.app.pool;
    let owner = sqlx::query_scalar("SELECT created_by FROM projects WHERE id=$1")
        .bind(fixture.project)
        .fetch_one(pool)
        .await
        .unwrap();
    let account = seed_account(pool, "tester@example.test", "member").await;
    add_membership(pool, fixture.project, account, "tester", owner).await;
    // Same PAT scopes as the member: the tester role alone must prevent task writes.
    create_pat(pool, account, &[fixture.project], &SCOPES, false, "Tester").await
}

pub(super) async fn verify(fixture: &Fixture) {
    let pool = &fixture.app.pool;
    assert_eq!(count_rows(pool, "visual_comments").await, 4);
    let tester_only: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM visual_comments c
         JOIN accounts a ON c.author_account_id=a.id AND a.email='tester@example.test'
         JOIN visual_captures s ON s.round_id=c.target_id AND s.created_by_account_id=a.id
         JOIN visual_rounds r ON r.id=s.round_id AND r.capture_id=s.id AND r.task_id IS NULL
         JOIN visual_annotations v ON v.capture_id=s.id AND v.note='Tester project intake'
         JOIN events e ON e.project_id=c.project_id AND e.type='comment.created'
              AND e.payload->>'comment_id'=c.id::text AND e.task_id IS NULL
         JOIN audit_events audit ON audit.project_id=c.project_id AND audit.action='comment.created'
              AND audit.metadata->>'comment_id'=c.id::text
         WHERE c.project_id=$1 AND c.revision=1 AND NOT c.deleted AND c.target_kind='round'
           AND c.body='Tester round feedback' AND c.parent_id IS NULL AND s.task_id IS NULL
           AND NOT EXISTS (SELECT 1 FROM visual_task_links l WHERE l.capture_id=s.id)",
    )
    .bind(fixture.project)
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!(tester_only, 1);
    let comments = sqlx::query(
        "SELECT c.id, c.parent_id, c.target_kind, c.target_id, c.author_account_id, c.body,
                a.email, l.task_id, l.round_id, e.payload, audit.metadata
         FROM visual_comments c
         JOIN accounts a ON c.author_account_id=a.id
         JOIN visual_task_links l ON l.project_id=c.project_id AND l.kind='attached'
         JOIN events e ON e.project_id=c.project_id AND e.type='comment.created'
              AND e.payload->>'comment_id'=c.id::text AND e.task_id=l.task_id
         JOIN audit_events audit ON audit.project_id=c.project_id AND audit.action='comment.created'
              AND audit.metadata->>'comment_id'=c.id::text
         WHERE c.project_id=$1 AND c.revision=1 AND NOT c.deleted ORDER BY e.seq",
    )
    .bind(fixture.project)
    .fetch_all(pool)
    .await
    .unwrap();
    assert_eq!(comments.len(), 3);
    let parent: Uuid = comments[0].get("id");
    let reply: Uuid = comments[1].get("id");
    let recipient: Uuid = comments[0].get("author_account_id");
    let task: Uuid = comments[0].get("task_id");
    let round: Uuid = comments[0].get("round_id");
    for (index, row) in comments.iter().enumerate() {
        let target = if index == 2 { round } else { task };
        let kind = if index == 2 { "round" } else { "task" };
        let author = if index == 0 { "tester" } else { "extension" };
        let expected_parent = (index == 1).then_some(parent);
        assert_eq!(
            row.get::<&str, _>("email"),
            format!("{author}@example.test")
        );
        assert_eq!(row.get::<&str, _>("target_kind"), kind);
        assert_eq!(row.get::<Uuid, _>("target_id"), target);
        assert_eq!(row.get::<Option<Uuid>, _>("parent_id"), expected_parent);
        let body: &str = row.get("body");
        assert!(body.starts_with(["Tester note", "Panel reply", "Round note"][index]));
        for field in ["metadata", "payload"] {
            let record: Value = row.get(field);
            assert_eq!(record["target_id"], json!(target));
            assert_eq!(record["target_kind"], kind);
            assert_eq!(record["parent_id"], json!(expected_parent));
            assert!(!record.to_string().contains(body));
        }
    }
    assert_eq!(count_rows(pool, "notifications").await, 1);
    let events = sqlx::query(
        "SELECT n.id, n.account_id, n.task_id, n.dedupe_key, e.stream_id, e.payload
         FROM events e LEFT JOIN notifications n ON e.payload->>'notification_id'=n.id::text
          AND n.kind='comment_reply' AND n.project_id=$1 AND n.read_at IS NULL
          AND n.round_id IS NULL AND e.project_id IS NULL
         WHERE e.type='notification.created'",
    )
    .bind(fixture.project)
    .fetch_all(pool)
    .await
    .unwrap();
    assert_eq!(events.len(), 1);
    let event = &events[0];
    assert_eq!(event.get::<Uuid, _>("account_id"), recipient);
    assert_eq!(event.get::<Uuid, _>("task_id"), task);
    assert_eq!(
        event.get::<&str, _>("dedupe_key"),
        format!("comment_reply:{reply}")
    );
    assert_eq!(
        event.get::<&str, _>("stream_id"),
        format!("account:{recipient}")
    );
    assert_eq!(
        event.get::<Value, _>("payload"),
        json!({
            "notification_id": event.get::<Uuid, _>("id"), "account_id": recipient,
            "kind": "comment_reply", "project_id": fixture.project
        })
    );
}
