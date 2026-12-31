//! P5-07: compare the public projections of the same persisted snapshot.

mod p2_07_support;
#[path = "p5_02_support/mod.rs"]
mod p5_support;
mod support;

use axum::http::{Method, StatusCode};
use p2_07_support::{login, seed_account, seed_project, send_json};
use p5_support::*;
use serde_json::json;
use support::db::migrated_test_db_or_skip;
use uuid::Uuid;

#[tokio::test]
async fn review_badge_requires_both_historical_teams() {
    use p2_07_support::{bearer_headers, create_pat};
    let Some(db) = migrated_test_db_or_skip("board_review_teams").await else {
        return;
    };
    let app = default_app(&db);
    let owner = seed_account(&app.pool, "scope@example.test", "owner").await;
    let project = seed_project(&app.pool, "review-scope", owner).await;
    let token = create_pat(
        &app.pool,
        owner,
        &[project],
        &["task:read", "project:read"],
        true,
        "Review",
    )
    .await;
    let other = Uuid::now_v7();
    sqlx::query("INSERT INTO teams (id,project_id,name,slug) VALUES ($1,$2,'Other','other')")
        .bind(other)
        .bind(project)
        .execute(&app.pool)
        .await
        .unwrap();
    let local: Uuid = sqlx::query_scalar("SELECT id FROM teams WHERE project_id=$1 AND is_default")
        .bind(project)
        .fetch_one(&app.pool)
        .await
        .unwrap();
    let task = Uuid::now_v7();
    sqlx::query("INSERT INTO tasks (id,project_id,team_id,title,status) VALUES ($1,$2,$3,'Review','review')")
        .bind(task).bind(project).bind(local).execute(&app.pool).await.unwrap();
    sqlx::query(
        "INSERT INTO runs (id,task_id,attempt_number,status,agent_team_id,reviewer_team_id)
        VALUES (gen_random_uuid(),$1,1,'waiting_for_approval',$2,$3)",
    )
    .bind(task)
    .bind(local)
    .bind(other)
    .execute(&app.pool)
    .await
    .unwrap();
    for team in [local, other] {
        sqlx::query(
            "INSERT INTO personal_access_token_teams(token_id,team_id,created_at)
            SELECT id,$1,now() FROM personal_access_tokens WHERE account_id=$2",
        )
        .bind(team)
        .bind(owner)
        .execute(&app.pool)
        .await
        .unwrap();
        let board = send_json(
            &app,
            Method::GET,
            &format!("/api/v1/projects/{project}/board"),
            bearer_headers(&token),
            None,
        )
        .await;
        assert_eq!(
            board.body["items"][0]["needs_attention"],
            team == other,
            "{}",
            board.text
        );
    }
}

#[tokio::test]
async fn proof_badge_follows_confirmation_without_changing_the_running_task() {
    use atrium_contracts::capture::RoundArtifactKind;
    use atrium_server::visual::{ProofRoundArtifactInput, ProofRoundInput, create_proof_round};
    let Some(db) = migrated_test_db_or_skip("board_proof").await else {
        return;
    };
    let app = default_app(&db);
    let owner = seed_account(&app.pool, "proof@example.test", "owner").await;
    let project = seed_project(&app.pool, "board-proof", owner).await;
    let session = login(&app, "proof@example.test").await;
    let task = create_task(
        &app.pool,
        project,
        owner,
        atrium_core::TaskKind::VisualTask,
        "Proof",
    )
    .await;
    queue_task(&app.pool, task, owner).await;
    let worker = seed_worker(&app.pool, "proof-worker").await;
    let run = claim_task(&app.pool, project, worker).await.run.unwrap();
    let mut meta = screenshot_metadata(320, 200, vec![]);
    meta["task_id"] = json!(task);
    let capture = upload_capture(
        &app,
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
    let (artifact_id, _, _) =
        seed_artifact_for_proof(&app, project, Some(task), owner, &png_bytes(320, 200, 2)).await;
    let proof = create_proof_round(
        &app.pool,
        &ProofRoundInput {
            project_id: project,
            task_id: task,
            run_id: run.id,
            capture_id: serde_json::from_value(capture.body["capture"]["id"].clone()).unwrap(),
            actor_kind: "worker".into(),
            actor_id: worker.to_string(),
            created_by_account_id: None,
            summary: None,
            source_client: Some("worker".into()),
            artifacts: vec![ProofRoundArtifactInput {
                kind: RoundArtifactKind::Screenshot,
                artifact_id,
            }],
        },
        time::OffsetDateTime::now_utc(),
    )
    .await
    .unwrap();
    let check = async |pending: bool| {
        let board = send_json(
            &app,
            Method::GET,
            &format!("/api/v1/projects/{project}/board"),
            session.read_headers(),
            None,
        )
        .await;
        let card = &board.body["items"][0];
        assert_eq!(card["status"], "running");
        assert_eq!(card["needs_attention"], pending);
        if pending {
            assert_eq!(card["needs_attention_reason"], "proof_ready");
        }
        let attention = send_json(
            &app,
            Method::GET,
            &format!("/api/v1/projects/{project}/needs-attention"),
            session.read_headers(),
            None,
        )
        .await;
        assert_eq!(attention.body["total"], u32::from(pending));
    };
    check(true).await;
    let confirm = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/tasks/{task}/confirm"),
        session.mutation_headers(),
        Some(&json!({"round_id":proof.round.id})),
    )
    .await;
    assert_eq!(confirm.status, StatusCode::OK, "{}", confirm.text);
    check(false).await;
}

#[tokio::test]
async fn attention_on_cards_children_and_rollups() {
    let Some(db) = migrated_test_db_or_skip("board_attention").await else {
        return;
    };
    let app = default_app(&db);
    let owner = seed_account(&app.pool, "board@example.test", "owner").await;
    let project = seed_project(&app.pool, "board-attention", owner).await;
    let session = login(&app, "board@example.test").await;
    let root = create_task(
        &app.pool,
        project,
        owner,
        atrium_core::TaskKind::Implementation,
        "Goal",
    )
    .await;
    sqlx::query(
        "INSERT INTO tasks (id, project_id, parent_id, title, status, needs_attention_reason,
          last_feedback_signature, same_signature_streak, infra_attempts,max_infra_attempts)
         SELECT gen_random_uuid(), $1, $2, title, status, reason, signature, streak, infra,5
         FROM (VALUES
          ('human','review',NULL,NULL,0,0), ('merge','review',NULL,NULL,0,0),
          ('repeat','ready',NULL,'repeat',2,0), ('infra','blocked','merge_conflict',NULL,0,5),
          ('manual','backlog','Manual intervention',NULL,0,0),
          ('finished','done','old', 'repeat',2,5)) AS f(title,status,reason,signature,streak,infra)"
    ).bind(project).bind(root).execute(&app.pool).await.unwrap();
    sqlx::query(
        "INSERT INTO runs (id,task_id,attempt_number,status)
         SELECT gen_random_uuid(), id, 1, CASE title WHEN 'human' THEN 'waiting_for_approval' ELSE 'running' END
         FROM tasks WHERE parent_id=$1 AND status='review'"
    ).bind(root).execute(&app.pool).await.unwrap();
    let get = async |url: String| {
        let response = send_json(&app, Method::GET, &url, session.read_headers(), None).await;
        assert_eq!(response.status, StatusCode::OK, "{}", response.text);
        response.body
    };
    let base = format!("/api/v1/projects/{project}");
    let board = get(format!("{base}/board?expanded={root}")).await;
    let goal = &board["items"][0];
    assert_eq!(goal["attention_child_count"], 4);
    let children = get(format!("/api/v1/tasks/{root}/children")).await;
    let attention = get(format!("{base}/needs-attention")).await;
    assert_eq!(attention["total"], 4);
    for cards in [&goal["children"], &children["items"]] {
        assert_eq!(cards.as_array().unwrap().len(), 6);
        for card in cards.as_array().unwrap() {
            let item = attention["items"]
                .as_array()
                .unwrap()
                .iter()
                .find(|i| i["title"] == card["title"]);
            assert_eq!(card["needs_attention"], item.is_some(), "{card}");
            match card["title"].as_str().unwrap() {
                "merge" | "finished" => assert!(item.is_none()),
                "human" => assert_eq!(item.unwrap()["reasons"], json!(["awaiting_human_review"])),
                "repeat" => assert_eq!(
                    item.unwrap()["reasons"],
                    json!(["repeated_failure_signature"])
                ),
                "infra" => assert_eq!(
                    item.unwrap()["reasons"],
                    json!(["blocked", "attempts_exhausted", "merge_conflict"])
                ),
                "manual" => assert_eq!(item.unwrap()["detail"], "Manual intervention"),
                _ => panic!("unexpected card {card}"),
            }
        }
    }
}

#[tokio::test]
async fn count_before_truncation_and_break_priority_ties_by_creation() {
    let Some(db) = migrated_test_db_or_skip("attention_order").await else {
        return;
    };
    let app = default_app(&db);
    let owner = seed_account(&app.pool, "order@example.test", "owner").await;
    let project = seed_project(&app.pool, "attention-order", owner).await;
    let session = login(&app, "order@example.test").await;
    let first = Uuid::max();
    sqlx::query(
        "INSERT INTO tasks (id, project_id, title, attempts_used, max_attempts, created_at)
         SELECT CASE WHEN n=1 THEN $2 ELSE gen_random_uuid() END, $1, n::text, 3, 3,
                now() + n * interval '1 second' FROM generate_series(1,201) n",
    )
    .bind(project)
    .bind(first)
    .execute(&app.pool)
    .await
    .unwrap();
    let base = format!("/api/v1/projects/{project}");
    let response = send_json(
        &app,
        Method::GET,
        &format!("{base}/needs-attention"),
        session.read_headers(),
        None,
    )
    .await;
    let body = response.body;
    assert_eq!(body["total"], 201);
    assert_eq!(body["counts"][0]["count"], 201);
    assert_eq!(body["truncated"], true);
    assert_eq!(body["items"][0]["title"], "1");
    assert_eq!(body["items"][199]["title"], "200");
    let board = send_json(
        &app,
        Method::GET,
        &format!("{base}/board?q=201"),
        session.read_headers(),
        None,
    )
    .await;
    assert_eq!(board.body["items"][0]["needs_attention"], true);
}
