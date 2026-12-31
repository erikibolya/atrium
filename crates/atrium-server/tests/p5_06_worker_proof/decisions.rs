//! P5-07 authenticated Hub actions on the same real worker proof as P5-06.
use super::*;

pub(super) async fn confirmed(app: &TestApp, s: &Setup, mut before: Value, round: &Value) {
    let pool = &app.pool;
    // Nothing in the queue, approval or accounting snapshots can change.
    assert_eq!(before[3], 0);
    before[3] = json!(1);
    assert_eq!(gates(app).await, before);
    let confirmation: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM visual_confirmations c
         JOIN visual_rounds r ON r.id=c.round_id AND r.task_id=c.task_id AND r.kind='proof'
         JOIN events e ON e.task_id=c.task_id AND e.type='proof.confirmed'
            AND e.payload->>'round_id'=c.round_id::text AND e.project_id=c.project_id
         JOIN audit_events a ON a.project_id=c.project_id AND a.action='proof.confirmed'
            AND a.metadata->>'round_id'=c.round_id::text
         WHERE c.project_id=$1 AND c.task_id=$2 AND c.round_id::text=$3
           AND c.actor_account_id=$4 AND r.run_id=$5 AND c.note='Layout checked at 360 px.'
           AND e.payload->>'actor_account_id'=c.actor_account_id::text
           AND e.payload->>'acknowledgement_only'='true'
           AND a.metadata->>'acknowledgement_only'='true' AND a.metadata->>'note_present'='true'
           AND a.metadata->>'merge_performed'='false' AND a.metadata->>'review_changed'='false'
           AND strpos(e.payload::text,c.note)=0 AND strpos(a.metadata::text,c.note)=0",
    )
    .bind(s.project)
    .bind(s.task_id)
    .bind(round.as_str().unwrap())
    .bind(s.owner)
    .bind(s.run_id)
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!(confirmation, 1);
    assert_eq!(count_rows(pool, "visual_comments").await, 2);
    let replies: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM visual_comments c
         JOIN visual_comments p ON c.parent_id=p.id AND p.parent_id IS NULL
           AND p.target_id=c.target_id AND p.target_kind=c.target_kind AND p.project_id=c.project_id
         WHERE c.project_id=$1 AND c.target_kind='task' AND c.target_id=$2
           AND c.author_account_id=$3 AND p.author_account_id=$3 AND NOT c.deleted AND NOT p.deleted
           AND p.body='Review <b>position</b> before sign-off.' AND c.body='Compared <em>both</em> images.'",
    )
    .bind(s.project)
    .bind(s.task_id)
    .bind(s.owner)
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!(replies, 1);
    let comments = event_payloads(pool, s.project, "comment.created").await;
    assert_eq!(comments.len(), 2);
    assert_eq!(comments[1]["parent_id"], comments[0]["comment_id"]);
    assert_eq!(
        sqlx::query_scalar::<_, i64>(
            "SELECT count(*) FROM notifications WHERE kind='comment_reply'"
        )
        .fetch_one(pool)
        .await
        .unwrap(),
        0,
        "replying to one's own comment must not generate a notification"
    );
}

pub(super) async fn stopped(app: &TestApp, s: &Setup, before: &Value) {
    let pool = &app.pool;
    let count: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM tasks t
         JOIN runs r ON r.task_id=t.id AND r.id=$3 AND r.status='cancelled'
         JOIN worker_commands c ON c.id=$4 AND c.status='cancelled'
         JOIN events e ON e.project_id=t.project_id AND e.task_id=t.id AND e.type='task.stop_requested'
         JOIN audit_events a ON a.project_id=t.project_id AND a.action='task.stop_requested'
          AND a.metadata->>'task_id'=t.id::text
         WHERE t.id=$1 AND t.project_id=$2 AND t.status='cancelled'
           AND e.payload->>'reason'='Pause for a manual check.' AND a.metadata->>'reason'=e.payload->>'reason'
           AND a.metadata->>'task_status'='cancelled' AND e.payload->>'cancelled_run_count'='1'
           AND e.payload->>'cancelled_command_count'='1'",
    )
    .bind(s.task_id)
    .bind(s.project)
    .bind(s.run_id)
    .bind(s.claimed.command.id)
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!(count, 1);
    for (table, expected) in [
        ("tasks", 1),
        ("runs", 1),
        ("worker_commands", 1),
        ("visual_confirmations", 0),
        ("review_decisions", 0),
        ("visual_captures", 1),
        ("visual_rounds", 2),
        ("visual_round_artifacts", 2),
        // The intake uses visual_annotations. The worker's separate
        // annotation lives in the immutable proof round metadata.
        ("visual_annotations", 1),
        ("visual_proof_round_metadata", 1),
        ("artifacts", 2),
    ] {
        assert_eq!(count_rows(pool, table).await, expected, "{table}");
    }
    let after = send_json(
        app,
        Method::GET,
        &format!("/api/v1/tasks/{}/visual-proof", s.task_id),
        s.session.read_headers(),
        None,
    )
    .await;
    assert_eq!(after.status, StatusCode::OK);
    for field in [
        "original_annotations",
        "proof_annotations",
        "original_artifacts",
        "proof_artifacts",
        "original_round",
        "latest_proof_round",
    ] {
        assert_eq!(after.body[field], before[field], "{field}");
    }
}
