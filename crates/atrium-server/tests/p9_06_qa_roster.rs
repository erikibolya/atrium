//! QA canonical role and default project roster bootstrap/backfill tests.

#![allow(clippy::too_many_lines)]

#[path = "p7_03_support/mod.rs"]
mod p7_03_support;
#[path = "support/mod.rs"]
mod support;

use std::collections::BTreeSet;

use atrium_core::DEFAULT_ROSTER;
use axum::http::{Method, StatusCode};
use serde_json::json;
use sqlx::PgPool;
use time::OffsetDateTime;
use uuid::Uuid;

use p7_03_support::{TestApp, login, seed_account, send, send_json};
use support::db::{empty_test_db_or_skip, migrated_test_db_or_skip};

fn dt(value: &str) -> OffsetDateTime {
    let ts = atrium_contracts::time::Timestamp::parse(value).expect("parse timestamp");
    OffsetDateTime::from_unix_timestamp_nanos(i128::from(ts.unix_millis()) * 1_000_000)
        .expect("convert timestamp")
}

async fn apply_migrations_through_0023(pool: &PgPool) {
    for sql in [
        include_str!("../migrations/0001_baseline.sql"),
        include_str!("../migrations/0002_runtime.sql"),
        include_str!("../migrations/0003_artifacts.sql"),
        include_str!("../migrations/0004_worker_protocol.sql"),
        include_str!("../migrations/0005_budgets.sql"),
        include_str!("../migrations/0006_knowledge.sql"),
        include_str!("../migrations/0007_audit_tasks.sql"),
        include_str!("../migrations/0008_mcp.sql"),
        include_str!("../migrations/0009_supervisor.sql"),
        include_str!("../migrations/0010_updates.sql"),
        include_str!("../migrations/0011_artifacts_blob.sql"),
        include_str!("../migrations/0012_design.sql"),
        include_str!("../migrations/0013_visual.sql"),
        include_str!("../migrations/0014_preferences.sql"),
        include_str!("../migrations/0015_preview.sql"),
        include_str!("../migrations/0016_proof.sql"),
        include_str!("../migrations/0018_brief.sql"),
        include_str!("../migrations/0019_lifecycle.sql"),
        include_str!("../migrations/0020_teams.sql"),
        include_str!("../migrations/0021_project_schedule.sql"),
        include_str!("../migrations/0022_autonomy.sql"),
        include_str!("../migrations/0023_knowledge_curation.sql"),
    ] {
        sqlx::raw_sql(sql)
            .execute(pool)
            .await
            .expect("apply pre-roster migration");
    }
}

#[tokio::test]
async fn creating_project_bootstraps_default_team_roles_and_agent_roster() {
    let Some(db) = migrated_test_db_or_skip("qa_roster_project_bootstrap").await else {
        return;
    };
    let app = TestApp::new(&db, dt("2026-08-01T10:00:00.000Z"));
    let owner = seed_account(&app.pool, "p906-owner@example.test", "owner").await;
    let session = login(&app, "p906-owner@example.test").await;
    let created = send_json(
        &app,
        Method::POST,
        "/api/v1/projects",
        session.mutation_headers(),
        Some(&json!({"name": "Roster Project", "slug": "roster-project"})),
    )
    .await;
    assert_eq!(created.status, StatusCode::OK, "{}", created.text);
    let project_id = created.body["id"].as_str().unwrap().to_owned();

    let teams = send(
        &app,
        Method::GET,
        &format!("/api/v1/projects/{project_id}/teams"),
        session.read_headers(),
        None,
    )
    .await;
    assert_eq!(teams.status, StatusCode::OK, "{}", teams.text);
    let team_items = teams.body["items"].as_array().unwrap();
    assert!(
        team_items
            .iter()
            .any(|team| team["name"] == "Development" && team["is_default"] == true)
    );

    let roles = send(
        &app,
        Method::GET,
        &format!("/api/v1/projects/{project_id}/roles"),
        session.read_headers(),
        None,
    )
    .await;
    assert_eq!(roles.status, StatusCode::OK, "{}", roles.text);
    let role_keys: BTreeSet<&str> = roles.body["items"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|role| role["key"].as_str())
        .collect();
    for key in ["orchestrator", "designer", "programmer", "reviewer", "qa"] {
        assert!(role_keys.contains(key), "missing role {key}");
    }
    let qa_role = roles.body["items"]
        .as_array()
        .unwrap()
        .iter()
        .find(|role| role["key"] == "qa")
        .expect("qa role");
    assert_eq!(qa_role["is_system"], true);
    assert!(
        qa_role["prompt"]
            .as_str()
            .is_some_and(|prompt| prompt.to_lowercase().contains("qa"))
    );
    let designer_role = roles.body["items"]
        .as_array()
        .unwrap()
        .iter()
        .find(|role| role["key"] == "designer")
        .expect("designer role");
    assert_eq!(designer_role["is_system"], true);
    assert!(
        designer_role["prompt"]
            .as_str()
            .is_some_and(|prompt| prompt.to_lowercase().contains("designer"))
    );

    let agents = send(
        &app,
        Method::GET,
        &format!("/api/v1/projects/{project_id}/agents"),
        session.read_headers(),
        None,
    )
    .await;
    assert_eq!(agents.status, StatusCode::OK, "{}", agents.text);
    let agent_items = agents.body["items"].as_array().unwrap();
    assert_eq!(agent_items.len(), DEFAULT_ROSTER.len());
    assert!(agent_items.iter().any(|agent| agent["name"] == "Aria"
        && agent["role_key"] == "orchestrator"
        && agent["team_id"] == team_items[0]["id"]));
    let agent_roles: BTreeSet<&str> = agent_items
        .iter()
        .filter_map(|agent| agent["role_key"].as_str())
        .collect();
    for key in ["orchestrator", "designer", "programmer", "reviewer", "qa"] {
        assert!(agent_roles.contains(key), "missing roster role {key}");
    }
    assert_eq!(
        agent_items
            .iter()
            .filter(|agent| agent["role_key"] == "programmer")
            .count(),
        1
    );
    let nova = agent_items
        .iter()
        .find(|agent| agent["name"] == "Nova")
        .expect("Nova in roster");
    assert_eq!(nova["role_key"], "designer");
    let aria = agent_items
        .iter()
        .find(|agent| agent["name"] == "Aria")
        .expect("Aria in roster");
    assert_eq!(aria["system_managed"], true);
    assert_eq!(aria["immutable"], true);

    // QA role-scoped knowledge proposal is accepted through the API and DB constraint.
    let knowledge = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{project_id}/knowledge"),
        session.mutation_headers(),
        Some(&json!({
            "title": "QA verification guidance",
            "summary": "How QA verifies releases",
            "body": "Check acceptance criteria and regression coverage.",
            "scope": "role",
            "role_key": "qa",
            "citations": []
        })),
    )
    .await;
    assert_eq!(knowledge.status, StatusCode::OK, "{}", knowledge.text);
    assert_eq!(knowledge.body["role_key"], "qa");

    // Designer role-scoped knowledge proposal is accepted through the API and DB constraint.
    let designer_knowledge = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{project_id}/knowledge"),
        session.mutation_headers(),
        Some(&json!({
            "title": "Designer visual guidance",
            "summary": "How designers implement UI work",
            "body": "Use semantic tokens and add UI tests.",
            "scope": "role",
            "role_key": "designer",
            "citations": []
        })),
    )
    .await;
    assert_eq!(
        designer_knowledge.status,
        StatusCode::OK,
        "{}",
        designer_knowledge.text
    );
    assert_eq!(designer_knowledge.body["role_key"], "designer");

    // Settings flows still work on seeded agents: edit, disable, delete.
    let aria = agent_items
        .iter()
        .find(|agent| agent["name"] == "Aria")
        .unwrap();
    let aria_id = aria["id"].as_str().unwrap();
    let edited = send_json(
        &app,
        Method::PATCH,
        &format!("/api/v1/projects/{project_id}/agents/{aria_id}"),
        session.mutation_headers(),
        Some(&json!({"name": "Aria Prime"})),
    )
    .await;
    assert_eq!(edited.status, StatusCode::OK, "{}", edited.text);
    assert_eq!(edited.body["name"], "Aria Prime");
    assert_eq!(edited.body["system_managed"], true);
    assert_eq!(edited.body["immutable"], true);
    let disabled = send_json(
        &app,
        Method::PATCH,
        &format!("/api/v1/projects/{project_id}/agents/{aria_id}"),
        session.mutation_headers(),
        Some(&json!({"status": "disabled"})),
    )
    .await;
    assert_eq!(disabled.status, StatusCode::CONFLICT, "{}", disabled.text);
    let role_change = send_json(
        &app,
        Method::PATCH,
        &format!("/api/v1/projects/{project_id}/agents/{aria_id}"),
        session.mutation_headers(),
        Some(&json!({"role_key": "programmer"})),
    )
    .await;
    assert_eq!(
        role_change.status,
        StatusCode::CONFLICT,
        "{}",
        role_change.text
    );
    let delete_aria = send(
        &app,
        Method::DELETE,
        &format!("/api/v1/projects/{project_id}/agents/{aria_id}"),
        session.mutation_headers(),
        None,
    )
    .await;
    assert_eq!(
        delete_aria.status,
        StatusCode::CONFLICT,
        "{}",
        delete_aria.text
    );
    let second_orchestrator = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{project_id}/agents"),
        session.mutation_headers(),
        Some(&json!({"name": "Aria Two", "role_key": "orchestrator"})),
    )
    .await;
    assert_eq!(
        second_orchestrator.status,
        StatusCode::CONFLICT,
        "{}",
        second_orchestrator.text
    );
    let qa_agent = agent_items
        .iter()
        .find(|agent| agent["role_key"] == "qa")
        .unwrap();
    let deleted = send(
        &app,
        Method::DELETE,
        &format!(
            "/api/v1/projects/{project_id}/agents/{}",
            qa_agent["id"].as_str().unwrap()
        ),
        session.mutation_headers(),
        None,
    )
    .await;
    assert_eq!(deleted.status, StatusCode::NO_CONTENT, "{}", deleted.text);

    // Creating a project through direct SQL also bootstraps the same roster.
    let direct = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO projects (id, name, slug, default_branch, created_by) \
         VALUES ($1, 'Direct Project', 'direct-project', 'dev', $2)",
    )
    .bind(direct)
    .bind(owner)
    .execute(&app.pool)
    .await
    .expect("direct project insert");
    let direct_agents: i64 =
        sqlx::query_scalar("SELECT count(*) FROM agent_instances WHERE project_id = $1")
            .bind(direct)
            .fetch_one(&app.pool)
            .await
            .unwrap();
    assert_eq!(direct_agents, i64::try_from(DEFAULT_ROSTER.len()).unwrap());
}

#[tokio::test]
async fn roster_backfill_is_idempotent_and_preserves_user_changes() {
    let Some(db) = empty_test_db_or_skip("qa_roster_backfill").await else {
        return;
    };
    let pool = db.pool();
    apply_migrations_through_0023(pool).await;
    let account = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO accounts (id, email, display_name) VALUES ($1, 'legacy@example.test', 'Legacy')",
    )
    .bind(account)
    .execute(pool)
    .await
    .expect("insert account");
    let legacy = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO projects (id, name, slug, default_branch, created_by) \
         VALUES ($1, 'Development', 'development', 'dev', $2)",
    )
    .bind(legacy)
    .bind(account)
    .execute(pool)
    .await
    .expect("insert legacy project");
    let untouched = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO projects (id, name, slug, default_branch, created_by) \
         VALUES ($1, 'Handcrafted', 'handcrafted', 'dev', $2)",
    )
    .bind(untouched)
    .bind(account)
    .execute(pool)
    .await
    .expect("insert handcrafted project");
    let custom_role = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO roles (id, project_id, key, name, description, system, status) \
         VALUES ($1, $2, 'programmer', 'My Builder', 'Edited by user', false, 'active')",
    )
    .bind(custom_role)
    .bind(untouched)
    .execute(pool)
    .await
    .expect("insert custom legacy role");
    let custom_agent = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO agent_instances (id, project_id, role_id, role_key, name, status, desk_index) \
         VALUES ($1, $2, $3, 'programmer', 'Handcrafted Agent', 'disabled', 7)",
    )
    .bind(custom_agent)
    .bind(untouched)
    .bind(custom_role)
    .execute(pool)
    .await
    .expect("insert custom legacy agent");

    let backfill = include_str!("../migrations/0024_default_project_roster.sql");
    sqlx::raw_sql(backfill)
        .execute(pool)
        .await
        .expect("apply roster backfill");

    // Legacy zero-agent project receives default team, canonical roles incl. qa and roster.
    let legacy_agents: Vec<(String, String)> = sqlx::query_as(
        "SELECT name, role_key FROM agent_instances WHERE project_id = $1 ORDER BY desk_index",
    )
    .bind(legacy)
    .fetch_all(pool)
    .await
    .expect("legacy agents");
    assert_eq!(legacy_agents.len(), DEFAULT_ROSTER.len());
    assert!(
        legacy_agents
            .iter()
            .any(|(name, role)| name == "Aria" && role == "orchestrator")
    );
    let legacy_roles: BTreeSet<String> =
        sqlx::query_scalar("SELECT key FROM roles WHERE project_id = $1")
            .bind(legacy)
            .fetch_all(pool)
            .await
            .unwrap()
            .into_iter()
            .collect();
    for key in ["orchestrator", "programmer", "reviewer", "qa"] {
        assert!(legacy_roles.contains(key));
    }

    // A project that already had agents is marked bootstrapped without modification.
    let untouched_agents: Vec<(String, String, String)> =
        sqlx::query_as("SELECT name, status, role_key FROM agent_instances WHERE project_id = $1")
            .bind(untouched)
            .fetch_all(pool)
            .await
            .unwrap();
    assert_eq!(
        untouched_agents,
        vec![(
            "Handcrafted Agent".to_owned(),
            "disabled".to_owned(),
            "programmer".to_owned()
        )]
    );
    let custom_role_row: (String, String, bool) = sqlx::query_as(
        "SELECT name, description, system FROM roles WHERE project_id = $1 AND key = 'programmer'",
    )
    .bind(untouched)
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!(
        custom_role_row,
        ("My Builder".to_owned(), "Edited by user".to_owned(), false)
    );

    // Rerunning is idempotent.
    sqlx::raw_sql(backfill)
        .execute(pool)
        .await
        .expect("rerun roster backfill");
    let legacy_count: i64 =
        sqlx::query_scalar("SELECT count(*) FROM agent_instances WHERE project_id = $1")
            .bind(legacy)
            .fetch_one(pool)
            .await
            .unwrap();
    assert_eq!(legacy_count, i64::try_from(DEFAULT_ROSTER.len()).unwrap());

    // Customize, disable and delete seeded agents; rerunning preserves all user changes.
    let aria_id: Uuid = sqlx::query_scalar(
        "SELECT id FROM agent_instances WHERE project_id = $1 AND name = 'Aria'",
    )
    .bind(legacy)
    .fetch_one(pool)
    .await
    .unwrap();
    let milo_id: Uuid = sqlx::query_scalar(
        "SELECT id FROM agent_instances WHERE project_id = $1 AND name = 'Milo'",
    )
    .bind(legacy)
    .fetch_one(pool)
    .await
    .unwrap();
    let nova_id: Uuid = sqlx::query_scalar(
        "SELECT id FROM agent_instances WHERE project_id = $1 AND name = 'Nova'",
    )
    .bind(legacy)
    .fetch_one(pool)
    .await
    .unwrap();
    sqlx::query("UPDATE agent_instances SET name = 'Aria Custom' WHERE id = $1")
        .bind(aria_id)
        .execute(pool)
        .await
        .unwrap();
    sqlx::query("UPDATE agent_instances SET status = 'disabled' WHERE id = $1")
        .bind(milo_id)
        .execute(pool)
        .await
        .unwrap();
    sqlx::query("DELETE FROM agent_instances WHERE id = $1")
        .bind(nova_id)
        .execute(pool)
        .await
        .unwrap();

    sqlx::raw_sql(backfill)
        .execute(pool)
        .await
        .expect("rerun after user changes");
    let aria_name: String = sqlx::query_scalar("SELECT name FROM agent_instances WHERE id = $1")
        .bind(aria_id)
        .fetch_one(pool)
        .await
        .unwrap();
    assert_eq!(aria_name, "Aria Custom");
    let milo_status: String =
        sqlx::query_scalar("SELECT status FROM agent_instances WHERE id = $1")
            .bind(milo_id)
            .fetch_one(pool)
            .await
            .unwrap();
    assert_eq!(milo_status, "disabled");
    let deleted_still_gone: i64 =
        sqlx::query_scalar("SELECT count(*) FROM agent_instances WHERE id = $1")
            .bind(nova_id)
            .fetch_one(pool)
            .await
            .unwrap();
    assert_eq!(deleted_still_gone, 0);
    let final_count: i64 =
        sqlx::query_scalar("SELECT count(*) FROM agent_instances WHERE project_id = $1")
            .bind(legacy)
            .fetch_one(pool)
            .await
            .unwrap();
    assert_eq!(
        final_count,
        i64::try_from(DEFAULT_ROSTER.len() - 1).unwrap()
    );

    db.cleanup().await.expect("cleanup");
}
