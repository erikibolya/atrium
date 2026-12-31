//! P5-07: task counts follow Board before pagination and respect historical grants.

mod p2_07_support;
#[path = "p5_02_support/mod.rs"]
mod p5_support;
mod support;

use axum::http::{HeaderMap, Method, StatusCode};
use p2_07_support::{bearer_headers, create_pat, login, seed_account, seed_project, send_json};
use serde_json::Value;
use support::db::migrated_test_db_or_skip;
use uuid::Uuid;

fn check_metrics(metrics: &Value, expected: usize) {
    assert_eq!(metrics["tasks"]["needs_attention_tasks"], expected);
    assert_eq!(metrics["loop_summary"]["needs_attention_tasks"], expected);
}

#[tokio::test]
async fn counts_are_unpaged_and_use_the_callers_snapshot() {
    use atrium_contracts::metrics::MetricsQuery;
    use atrium_server::metrics::MetricsService;
    use atrium_server::metrics::service::set_repeatable_read_read_only;

    let Some(db) = migrated_test_db_or_skip("metrics_attention_snapshot").await else {
        return;
    };
    let pool = db.pool();
    let owner = seed_account(pool, "snapshot@example.test", "owner").await;
    let project = seed_project(pool, "snapshot", owner).await;
    sqlx::query(
        "INSERT INTO tasks (id,project_id,title,status,kind)
         SELECT gen_random_uuid(),$1,'Manual review','review','implementation'
         FROM generate_series(1,201)
         UNION ALL SELECT gen_random_uuid(),$1,'Studio','blocked','design_study'",
    )
    .bind(project)
    .execute(pool)
    .await
    .unwrap();
    let mut tx = pool.begin().await.unwrap();
    set_repeatable_read_read_only(&mut tx).await.unwrap();
    let service = MetricsService::new(pool.clone());
    let query = MetricsQuery::default();
    let now = time::OffsetDateTime::now_utc();
    let before = service
        .load_project_metrics_in_tx(&mut tx, project, &query, now)
        .await
        .unwrap();
    assert_eq!(before.tasks.total_tasks, 202);
    assert_eq!(before.tasks.blocked_tasks, 1);
    assert_eq!(before.tasks.needs_attention_tasks, 201);
    sqlx::query("UPDATE tasks SET status='done' WHERE project_id=$1 AND status='review'")
        .bind(project)
        .execute(pool)
        .await
        .unwrap();
    let same = service
        .load_ops_metrics_in_tx(&mut tx, &query, now)
        .await
        .unwrap();
    assert_eq!(same.tasks.needs_attention_tasks, 201);
    assert_eq!(same.projects[0].needs_attention_tasks, 201);
    tx.commit().await.unwrap();
    let after = service.load_ops_metrics(&query, now).await.unwrap();
    assert_eq!(after.tasks.needs_attention_tasks, 0);
    assert_eq!(after.projects[0].needs_attention_tasks, 0);
}

async fn seed_tasks(pool: &sqlx::PgPool, project: Uuid, foreign: Uuid) -> (Uuid, Uuid) {
    let local: Uuid = sqlx::query_scalar("SELECT id FROM teams WHERE project_id=$1 AND is_default")
        .bind(project)
        .fetch_one(pool)
        .await
        .unwrap();
    let other = Uuid::now_v7();
    sqlx::query("INSERT INTO teams (id,project_id,name,slug) VALUES ($1,$2,'Other','other')")
        .bind(other)
        .bind(project)
        .execute(pool)
        .await
        .unwrap();
    sqlx::query(
        "INSERT INTO tasks (id,project_id,team_id,title,status,needs_attention_reason,
                            last_feedback_signature,same_signature_streak)
         VALUES (gen_random_uuid(),$1,$2,'Approval','review',NULL,NULL,0),
                (gen_random_uuid(),$1,$2,'Repeat','ready',NULL,'same',2),
                (gen_random_uuid(),$1,$2,'Done','done','old',NULL,0),
                (gen_random_uuid(),$1,$3,'Multiple','blocked','merge_conflict','same',2),
                (gen_random_uuid(),$4,NULL,'Foreign','review',NULL,NULL,0)",
    )
    .bind(project)
    .bind(local)
    .bind(other)
    .bind(foreign)
    .execute(pool)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO runs (id,task_id,attempt_number,status,agent_team_id,reviewer_team_id)
         SELECT gen_random_uuid(),id,1,'waiting_for_approval',$2,$3 FROM tasks
         WHERE project_id=$1 AND title='Approval'",
    )
    .bind(project)
    .bind(local)
    .bind(other)
    .execute(pool)
    .await
    .unwrap();
    (local, other)
}

#[tokio::test]
async fn metrics_follow_board_across_projects_and_historical_team_grants() {
    let Some(db) = migrated_test_db_or_skip("metrics_attention").await else {
        return;
    };
    let app = p5_support::default_app(&db);
    let owner = seed_account(&app.pool, "metrics@example.test", "owner").await;
    let project = seed_project(&app.pool, "attention", owner).await;
    let foreign = seed_project(&app.pool, "foreign", owner).await;
    let session = login(&app, "metrics@example.test").await;
    let (local, other) = seed_tasks(&app.pool, project, foreign).await;
    let get = async |url: String, headers: HeaderMap| {
        let response = send_json(&app, Method::GET, &url, headers, None).await;
        assert_eq!(response.status, StatusCode::OK, "{}", response.text);
        response.body
    };
    let base = format!("/api/v1/projects/{project}");
    let compare = async |query: String, headers: HeaderMap, expected: usize| {
        let board = get(format!("{base}/board{query}"), headers.clone()).await;
        let count = board["items"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|card| card["needs_attention"] == true)
            .count();
        assert_eq!(count, expected);
        let metrics = get(format!("{base}/metrics{query}"), headers).await;
        check_metrics(&metrics, count);
    };
    let all = get(format!("{base}/needs-attention"), session.read_headers()).await;
    assert_eq!(all["total"], 3);
    compare(String::new(), session.read_headers(), 3).await;
    let selected = format!("?team_id={local}");
    compare(selected.clone(), session.read_headers(), 2).await;
    for endpoint in ["metrics", "queue"] {
        let ops = get(format!("/api/v1/ops/{endpoint}"), session.read_headers()).await;
        if endpoint == "metrics" {
            assert_eq!(ops["tasks"]["needs_attention_tasks"], 4);
        }
        for (id, expected) in [(project, 3), (foreign, 1)] {
            let summary = ops["projects"]
                .as_array()
                .unwrap()
                .iter()
                .find(|row| row["project_id"] == id.to_string())
                .unwrap();
            assert_eq!(summary["needs_attention_tasks"], expected);
        }
    }
    let token = create_pat(
        &app.pool,
        owner,
        &[project],
        &["project:read"],
        true,
        "Read",
    )
    .await;
    for (team, expected) in [(local, 1), (other, 2)] {
        sqlx::query(
            "INSERT INTO personal_access_token_teams(token_id,team_id,created_at)
             SELECT id,$1,now() FROM personal_access_tokens WHERE account_id=$2",
        )
        .bind(team)
        .bind(owner)
        .execute(&app.pool)
        .await
        .unwrap();
        compare(selected.clone(), bearer_headers(&token), expected).await;
    }
}
