//! Canonical Designer role, visual/UI/UX routing, singleton system-managed Orchestrator and
//! migration 0049 backfill tests against real PostgreSQL.

#![allow(clippy::too_many_lines)]

#[path = "p7_03_support/mod.rs"]
mod p7_03_support;
#[path = "support/mod.rs"]
mod support;

use std::collections::BTreeSet;

use atrium_core::DEFAULT_ROSTER;
use atrium_core::knowledge::CURATOR_STABLE_KEYS;
use atrium_server::projects::roster::ensure_default_project_roster;
use axum::http::{Method, StatusCode};
use serde_json::json;
use sqlx::PgPool;
use time::OffsetDateTime;
use uuid::Uuid;

use p7_03_support::{TestApp, add_membership, login, seed_account, seed_project, send, send_json};
use support::db::{empty_test_db_or_skip, migrated_test_db_or_skip};

fn dt(value: &str) -> OffsetDateTime {
    let ts = atrium_contracts::time::Timestamp::parse(value).expect("parse timestamp");
    OffsetDateTime::from_unix_timestamp_nanos(i128::from(ts.unix_millis()) * 1_000_000)
        .expect("convert timestamp")
}

async fn apply_migrations_through_0048(pool: &PgPool) {
    atrium_server::db::migrations::MIGRATOR
        .run_to(48, pool)
        .await
        .expect("apply pre-upgrade migrations");
}

#[tokio::test]
async fn project_bootstrap_has_five_roles_designer_nova_and_immutable_aria() {
    let Some(db) = migrated_test_db_or_skip("p910_bootstrap_roles_roster").await else {
        return;
    };
    let app = TestApp::new(&db, dt("2026-08-01T10:00:00.000Z"));
    let _owner = seed_account(&app.pool, "p910-owner@example.test", "owner").await;
    let session = login(&app, "p910-owner@example.test").await;
    let created = send_json(
        &app,
        Method::POST,
        "/api/v1/projects",
        session.mutation_headers(),
        Some(&json!({"name": "Designer Project", "slug": "designer-project"})),
    )
    .await;
    assert_eq!(created.status, StatusCode::OK, "{}", created.text);
    let project_id = created.body["id"].as_str().unwrap().to_owned();

    let roles = send(
        &app,
        Method::GET,
        &format!("/api/v1/projects/{project_id}/roles"),
        session.read_headers(),
        None,
    )
    .await;
    assert_eq!(roles.status, StatusCode::OK, "{}", roles.text);
    let role_items = roles.body["items"].as_array().unwrap();
    let role_keys: BTreeSet<&str> = role_items
        .iter()
        .filter_map(|role| role["key"].as_str())
        .collect();
    assert_eq!(
        role_keys,
        BTreeSet::from(["orchestrator", "designer", "programmer", "reviewer", "qa"])
    );
    let designer = role_items
        .iter()
        .find(|role| role["key"] == "designer")
        .expect("designer role");
    assert_eq!(designer["is_system"], true);
    assert!(
        designer["prompt"]
            .as_str()
            .is_some_and(|prompt| prompt.contains("human-only"))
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
    let roster: Vec<(&str, &str)> = DEFAULT_ROSTER
        .iter()
        .map(|agent| (agent.name, agent.role_key))
        .collect();
    assert_eq!(
        roster,
        vec![
            ("Aria", "orchestrator"),
            ("Milo", "programmer"),
            ("Nova", "designer"),
            ("Vera", "reviewer"),
            ("Quinn", "qa"),
        ]
    );
    for (name, role) in roster {
        assert!(
            agent_items
                .iter()
                .any(|agent| agent["name"] == name && agent["role_key"] == role),
            "missing {name}/{role}"
        );
    }
    let aria = agent_items
        .iter()
        .find(|agent| agent["name"] == "Aria")
        .expect("Aria");
    assert_eq!(aria["system_managed"], true);
    assert_eq!(aria["immutable"], true);
    let aria_id = aria["id"].as_str().unwrap().to_owned();
    let orchestrator_role_id = role_items
        .iter()
        .find(|role| role["key"] == "orchestrator")
        .expect("orchestrator role")["id"]
        .as_str()
        .unwrap()
        .to_owned();
    for other in agent_items.iter().filter(|agent| agent["name"] != "Aria") {
        assert_eq!(other["system_managed"], false);
        assert_eq!(other["immutable"], false);
    }

    // Existing clients resend the current role fields while editing Aria; no-op role fields are
    // accepted and only an actual role change is rejected.
    let noop_role_edit = send_json(
        &app,
        Method::PATCH,
        &format!("/api/v1/projects/{project_id}/agents/{aria_id}"),
        session.mutation_headers(),
        Some(&json!({
            "name": "Aria Prime",
            "role_id": orchestrator_role_id,
            "role_key": "orchestrator",
            "status": "active"
        })),
    )
    .await;
    assert_eq!(
        noop_role_edit.status,
        StatusCode::OK,
        "{}",
        noop_role_edit.text
    );
    assert_eq!(noop_role_edit.body["name"], "Aria Prime");
    assert_eq!(noop_role_edit.body["role_key"], "orchestrator");
    assert_eq!(noop_role_edit.body["system_managed"], true);
    assert_eq!(noop_role_edit.body["immutable"], true);
    let current_client_edit = send_json(
        &app,
        Method::PATCH,
        &format!("/api/v1/projects/{project_id}/agents/{aria_id}"),
        session.mutation_headers(),
        Some(&json!({
            "name": "Aria Prime",
            "role_key": "orchestrator",
            "status": "active"
        })),
    )
    .await;
    assert_eq!(
        current_client_edit.status,
        StatusCode::OK,
        "{}",
        current_client_edit.text
    );
    assert_eq!(current_client_edit.body["role_key"], "orchestrator");
    assert_eq!(current_client_edit.body["system_managed"], true);

    // DB singleton/immutability guards and API rejection paths.
    let second_db = sqlx::query(
        "INSERT INTO agent_instances (id, project_id, role_key, name, status) \
         VALUES ($1, $2, 'orchestrator', 'Second Orchestrator', 'active')",
    )
    .bind(Uuid::now_v7())
    .bind(Uuid::parse_str(&project_id).unwrap())
    .execute(&app.pool)
    .await;
    assert!(second_db.is_err(), "DB must reject a second orchestrator");
    let disable_db = sqlx::query("UPDATE agent_instances SET status = 'disabled' WHERE id = $1")
        .bind(Uuid::parse_str(&aria_id).unwrap())
        .execute(&app.pool)
        .await;
    assert!(disable_db.is_err(), "DB must reject disabling Aria");
    let role_change_db =
        sqlx::query("UPDATE agent_instances SET role_key = 'programmer' WHERE id = $1")
            .bind(Uuid::parse_str(&aria_id).unwrap())
            .execute(&app.pool)
            .await;
    assert!(role_change_db.is_err(), "DB must reject role-changing Aria");
    let delete_db = sqlx::query("DELETE FROM agent_instances WHERE id = $1")
        .bind(Uuid::parse_str(&aria_id).unwrap())
        .execute(&app.pool)
        .await;
    assert!(delete_db.is_err(), "DB must reject deleting Aria");

    for (method, path, body, description) in [
        (
            Method::POST,
            format!("/api/v1/projects/{project_id}/agents"),
            Some(json!({"name": "Second", "role_key": "orchestrator"})),
            "create second orchestrator",
        ),
        (
            Method::PATCH,
            format!("/api/v1/projects/{project_id}/agents/{aria_id}"),
            Some(json!({"status": "disabled"})),
            "disable Aria",
        ),
        (
            Method::PATCH,
            format!("/api/v1/projects/{project_id}/agents/{aria_id}"),
            Some(json!({"role_key": "programmer"})),
            "change Aria role",
        ),
        (
            Method::DELETE,
            format!("/api/v1/projects/{project_id}/agents/{aria_id}"),
            None,
            "delete Aria",
        ),
    ] {
        let response = send_json(
            &app,
            method,
            &path,
            session.mutation_headers(),
            body.as_ref(),
        )
        .await;
        assert_eq!(
            response.status,
            StatusCode::CONFLICT,
            "{description}: {}",
            response.text
        );
    }

    // A team containing the system-managed Orchestrator cannot be archived or deleted.
    let team = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{project_id}/teams"),
        session.mutation_headers(),
        Some(&json!({"name": "Aria Team"})),
    )
    .await;
    assert_eq!(team.status, StatusCode::OK, "{}", team.text);
    let team_id = team.body["id"].as_str().unwrap().to_owned();
    let moved = send_json(
        &app,
        Method::PATCH,
        &format!("/api/v1/projects/{project_id}/agents/{aria_id}"),
        session.mutation_headers(),
        Some(&json!({"team_id": team_id})),
    )
    .await;
    assert_eq!(moved.status, StatusCode::OK, "{}", moved.text);
    let archive = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{project_id}/teams/{team_id}/archive"),
        session.mutation_headers(),
        None,
    )
    .await;
    archive.assert_error(StatusCode::CONFLICT, "conflict");

    // Every project still has exactly one system-managed orchestrator.
    let system_count: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM agent_instances WHERE project_id = $1 AND system_managed",
    )
    .bind(Uuid::parse_str(&project_id).unwrap())
    .fetch_one(&app.pool)
    .await
    .unwrap();
    assert_eq!(system_count, 1);

    let knowledge = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{project_id}/knowledge"),
        session.mutation_headers(),
        Some(&json!({
            "title": "Designer guidance",
            "summary": "Designer role knowledge",
            "body": "Use semantic tokens and add UI tests.",
            "scope": "role",
            "role_key": "designer",
            "citations": []
        })),
    )
    .await;
    assert_eq!(knowledge.status, StatusCode::OK, "{}", knowledge.text);
    let invalid = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{project_id}/knowledge"),
        session.mutation_headers(),
        Some(&json!({
            "title": "Invalid role",
            "body": "Should be rejected.",
            "scope": "role",
            "role_key": "tester",
            "citations": []
        })),
    )
    .await;
    invalid.assert_error(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");

    let slice = send(
        &app,
        Method::GET,
        &format!("/api/v1/projects/{project_id}/knowledge/active?role_key=designer"),
        session.read_headers(),
        None,
    )
    .await;
    assert_eq!(slice.status, StatusCode::OK, "{}", slice.text);
    let stable_keys: BTreeSet<&str> = slice.body["documents"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|doc| doc["stable_key"].as_str())
        .collect();
    assert!(stable_keys.contains("project-guidelines"));
    assert!(stable_keys.contains("role-guidelines-designer"));
    assert!(!stable_keys.contains("role-guidelines-programmer"));

    db.cleanup().await.expect("cleanup");
}

#[tokio::test]
async fn visual_ui_ux_tasks_route_to_designer_and_backend_tasks_to_programmer() {
    let Some(db) = migrated_test_db_or_skip("p910_task_routing").await else {
        return;
    };
    let app = TestApp::new(&db, dt("2026-08-01T10:00:00.000Z"));
    let _owner = seed_account(&app.pool, "p910-route@example.test", "owner").await;
    let session = login(&app, "p910-route@example.test").await;
    let created = send_json(
        &app,
        Method::POST,
        "/api/v1/projects",
        session.mutation_headers(),
        Some(&json!({"name": "Routing Project", "slug": "routing-project"})),
    )
    .await;
    assert_eq!(created.status, StatusCode::OK, "{}", created.text);
    let project_id = created.body["id"].as_str().unwrap().to_owned();

    for (body, expected_role) in [
        (json!({"title": "Polish the dashboard UI"}), "designer"),
        (
            json!({
                "title": "Improve onboarding flow",
                "description": "Refine the UX copy and responsive layout."
            }),
            "designer",
        ),
        (
            json!({"title": "Fix visual capture overlay", "kind": "visual_task"}),
            "designer",
        ),
        (
            json!({"title": "Refactor front-end components"}),
            "designer",
        ),
        (
            json!({"title": "Refactor front end components"}),
            "designer",
        ),
        (
            json!({
                "title": "Modernize settings screen",
                "description": "Improve the user interface and user experience."
            }),
            "designer",
        ),
        (
            json!({"title": "Implement database retry backoff"}),
            "programmer",
        ),
    ] {
        let task = send_json(
            &app,
            Method::POST,
            &format!("/api/v1/projects/{project_id}/tasks"),
            session.mutation_headers(),
            Some(&body),
        )
        .await;
        assert_eq!(task.status, StatusCode::OK, "{}", task.text);
        assert_eq!(
            task.body["role_key"], expected_role,
            "task {body} routed incorrectly: {}",
            task.text
        );
    }

    db.cleanup().await.expect("cleanup");
}

#[tokio::test]
async fn legacy_role_id_only_system_orchestrator_is_immutable_with_conflict_responses_and_metadata()
{
    let Some(db) = empty_test_db_or_skip("p910_legacy_role_id_orchestrator").await else {
        return;
    };
    let app = TestApp::new(&db, dt("2026-08-01T10:00:00.000Z"));
    apply_migrations_through_0048(&app.pool).await;
    let owner = seed_account(&app.pool, "p910-legacy-orchestrator@example.test", "owner").await;
    let project = seed_project(
        &app.pool,
        "legacy-orchestrator-project",
        "Legacy Orchestrator Project",
        owner,
    )
    .await;
    add_membership(&app.pool, project, owner, "manager", owner).await;

    // A pre-0049 row may reference the orchestrator role only through role_id.
    let legacy_aria_id: Uuid = sqlx::query_scalar(
        "SELECT id FROM agent_instances WHERE project_id = $1 AND name = 'Aria'",
    )
    .bind(project)
    .fetch_one(&app.pool)
    .await
    .expect("seeded Aria");
    sqlx::query("UPDATE agent_instances SET role_key = NULL WHERE id = $1")
        .bind(legacy_aria_id)
        .execute(&app.pool)
        .await
        .expect("convert Aria to legacy role_id-only row");

    // Keep the legacy row through the entire production migration path. The current
    // agents endpoint also reads historical run and team assignments.
    atrium_server::db::migrations::run(&app.pool)
        .await
        .expect("upgrade legacy orchestrator to the current schema");

    let raw_legacy: (Option<String>, Option<Uuid>, bool) = sqlx::query_as(
        "SELECT role_key, role_id, system_managed FROM agent_instances WHERE id = $1",
    )
    .bind(legacy_aria_id)
    .fetch_one(&app.pool)
    .await
    .expect("legacy orchestrator row");
    assert_eq!(raw_legacy.0, None);
    assert!(raw_legacy.1.is_some());
    assert!(raw_legacy.2);

    let session = login(&app, "p910-legacy-orchestrator@example.test").await;
    let agents = send(
        &app,
        Method::GET,
        &format!("/api/v1/projects/{project}/agents?role_key=orchestrator"),
        session.read_headers(),
        None,
    )
    .await;
    assert_eq!(agents.status, StatusCode::OK, "{}", agents.text);
    let items = agents.body["items"].as_array().unwrap();
    let legacy_aria = items
        .iter()
        .find(|agent| agent["id"] == legacy_aria_id.to_string())
        .expect("legacy orchestrator listed by role filter");
    assert_eq!(legacy_aria["role_key"], "orchestrator");
    assert_eq!(legacy_aria["system_managed"], true);
    assert_eq!(legacy_aria["immutable"], true);

    // Mutable display metadata still updates without rewriting the legacy row shape, including
    // when a client resends the current role fields as no-ops.
    let legacy_orchestrator_role_id = raw_legacy.1.expect("legacy orchestrator role id");
    let edited = send_json(
        &app,
        Method::PATCH,
        &format!("/api/v1/projects/{project}/agents/{legacy_aria_id}"),
        session.mutation_headers(),
        Some(&json!({
            "name": "Legacy Aria",
            "role_id": legacy_orchestrator_role_id,
            "role_key": "orchestrator",
            "status": "active"
        })),
    )
    .await;
    assert_eq!(edited.status, StatusCode::OK, "{}", edited.text);
    assert_eq!(edited.body["name"], "Legacy Aria");
    assert_eq!(edited.body["role_key"], "orchestrator");
    assert_eq!(edited.body["system_managed"], true);
    assert_eq!(edited.body["immutable"], true);
    let still_legacy: Option<String> =
        sqlx::query_scalar("SELECT role_key FROM agent_instances WHERE id = $1")
            .bind(legacy_aria_id)
            .fetch_one(&app.pool)
            .await
            .expect("legacy row after edit");
    assert_eq!(still_legacy, None);

    let programmer_role_id: Uuid =
        sqlx::query_scalar("SELECT id FROM roles WHERE project_id = $1 AND key = 'programmer'")
            .bind(project)
            .fetch_one(&app.pool)
            .await
            .expect("programmer role");
    for (method, path, body, description) in [
        (
            Method::PATCH,
            format!("/api/v1/projects/{project}/agents/{legacy_aria_id}"),
            Some(json!({"status": "disabled"})),
            "disable legacy orchestrator",
        ),
        (
            Method::PATCH,
            format!("/api/v1/projects/{project}/agents/{legacy_aria_id}"),
            Some(json!({"role_key": "programmer"})),
            "role-key change legacy orchestrator",
        ),
        (
            Method::PATCH,
            format!("/api/v1/projects/{project}/agents/{legacy_aria_id}"),
            Some(json!({"role_id": programmer_role_id})),
            "role-id change legacy orchestrator",
        ),
        (
            Method::DELETE,
            format!("/api/v1/projects/{project}/agents/{legacy_aria_id}"),
            None,
            "delete legacy orchestrator",
        ),
    ] {
        let response = send_json(
            &app,
            method,
            &path,
            session.mutation_headers(),
            body.as_ref(),
        )
        .await;
        assert_eq!(
            response.status,
            StatusCode::CONFLICT,
            "{description}: {}",
            response.text
        );
        assert_eq!(
            response.body["error"]["code"], "conflict",
            "{description}: {}",
            response.text
        );
    }

    db.cleanup().await.expect("cleanup");
}

#[tokio::test]
async fn migration_0049_backfills_designer_guidelines_and_preserves_customized_agents_idempotently()
{
    let Some(db) = empty_test_db_or_skip("p910_migration_0049").await else {
        return;
    };
    let pool = db.pool();
    apply_migrations_through_0048(pool).await;
    let account = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO accounts (id, email, display_name) \
         VALUES ($1, 'legacy-design@example.test', 'Legacy')",
    )
    .bind(account)
    .execute(pool)
    .await
    .expect("insert account");

    let untouched = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO projects (id, name, slug, default_branch, created_by) \
         VALUES ($1, 'Legacy Default', 'legacy-default', 'dev', $2)",
    )
    .bind(untouched)
    .bind(account)
    .execute(pool)
    .await
    .expect("insert untouched project");
    let customized = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO projects (id, name, slug, default_branch, created_by) \
         VALUES ($1, 'Legacy Custom', 'legacy-custom', 'dev', $2)",
    )
    .bind(customized)
    .bind(account)
    .execute(pool)
    .await
    .expect("insert customized project");

    // Customize Nova in the second project: rename + disable it; also seed default guidelines
    // through the trusted SQL path so 0049 adds only the missing designer guideline.
    let custom_nova: Uuid = sqlx::query_scalar(
        "SELECT id FROM agent_instances WHERE project_id = $1 AND name = 'Nova'",
    )
    .bind(customized)
    .fetch_one(pool)
    .await
    .expect("custom Nova");
    sqlx::query(
        "UPDATE agent_instances SET name = 'Nova Custom', status = 'disabled' WHERE id = $1",
    )
    .bind(custom_nova)
    .execute(pool)
    .await
    .expect("customize Nova");
    let guideline_seed = include_str!("../migrations/0025_default_project_guidelines.sql");
    sqlx::raw_sql(guideline_seed)
        .execute(pool)
        .await
        .expect("seed legacy guidelines");

    // Third legacy project has no orchestrator and its maximum desk index (100000) is occupied.
    // Migration 0049 must still create the singleton Orchestrator instead of silently skipping.
    let saturated = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO projects (id, name, slug, default_branch, created_by) \
         VALUES ($1, 'Legacy Saturated', 'legacy-saturated', 'dev', $2)",
    )
    .bind(saturated)
    .bind(account)
    .execute(pool)
    .await
    .expect("insert saturated project");
    sqlx::query("DELETE FROM agent_instances WHERE project_id = $1 AND role_key = 'orchestrator'")
        .bind(saturated)
        .execute(pool)
        .await
        .expect("remove legacy orchestrator");
    let saturated_programmer_role: Uuid =
        sqlx::query_scalar("SELECT id FROM roles WHERE project_id = $1 AND key = 'programmer'")
            .bind(saturated)
            .fetch_one(pool)
            .await
            .expect("saturated programmer role");
    let saturated_team: Uuid =
        sqlx::query_scalar("SELECT id FROM teams WHERE project_id = $1 AND is_default")
            .bind(saturated)
            .fetch_one(pool)
            .await
            .expect("saturated default team");
    sqlx::query(
        "INSERT INTO agent_instances \
         (id, project_id, role_id, role_key, team_id, name, status, desk_index) \
         VALUES ($1, $2, $3, 'programmer', $4, 'Max Desk', 'active', 100000)",
    )
    .bind(Uuid::now_v7())
    .bind(saturated)
    .bind(saturated_programmer_role)
    .bind(saturated_team)
    .execute(pool)
    .await
    .expect("occupy maximum desk index");

    let migration = include_str!("../migrations/0049_designer_orchestrator_singleton.sql");
    sqlx::raw_sql(migration)
        .execute(pool)
        .await
        .expect("apply 0049 migration");

    // Untouched default Nova becomes designer; Aria is system-managed.
    let untouched_agents: Vec<(String, String, bool)> = sqlx::query_as(
        "SELECT name, role_key, system_managed FROM agent_instances \
         WHERE project_id = $1 ORDER BY desk_index",
    )
    .bind(untouched)
    .fetch_all(pool)
    .await
    .expect("untouched agents");
    assert!(
        untouched_agents
            .iter()
            .any(|(name, role, _)| name == "Nova" && role == "designer")
    );
    assert!(
        untouched_agents
            .iter()
            .any(|(name, role, system)| name == "Aria" && role == "orchestrator" && *system)
    );
    // Customized Nova keeps its name, role and disabled status.
    let custom_agent: (String, String, String, bool) = sqlx::query_as(
        "SELECT name, role_key, status, system_managed FROM agent_instances WHERE id = $1",
    )
    .bind(custom_nova)
    .fetch_one(pool)
    .await
    .expect("custom agent preserved");
    assert_eq!(
        custom_agent,
        (
            "Nova Custom".to_owned(),
            "programmer".to_owned(),
            "disabled".to_owned(),
            false
        )
    );

    let saturated_orchestrators: Vec<(String, bool, Option<i32>)> = sqlx::query_as(
        "SELECT name, system_managed, desk_index FROM agent_instances \
         WHERE project_id = $1 AND role_key = 'orchestrator'",
    )
    .bind(saturated)
    .fetch_all(pool)
    .await
    .expect("saturated orchestrator");
    assert_eq!(saturated_orchestrators.len(), 1);
    assert_eq!(saturated_orchestrators[0].0, "Aria");
    assert!(saturated_orchestrators[0].1);
    assert_eq!(saturated_orchestrators[0].2, Some(0));
    let max_desk_rows: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM agent_instances \
         WHERE project_id = $1 AND name = 'Max Desk' AND desk_index = 100000",
    )
    .bind(saturated)
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!(max_desk_rows, 1);

    // Designer role and designer default guideline exist for both projects.
    for project in [untouched, customized, saturated] {
        let designer_role: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM roles WHERE project_id = $1 AND key = 'designer' AND system",
        )
        .bind(project)
        .fetch_one(pool)
        .await
        .unwrap();
        assert_eq!(designer_role, 1);
    }
    let docs: Vec<(String, String)> = sqlx::query_as(
        "SELECT stable_key, status FROM knowledge_documents \
         WHERE project_id = $1 AND stable_key = 'role-guidelines-designer'",
    )
    .bind(untouched)
    .fetch_all(pool)
    .await
    .expect("designer guideline");
    assert_eq!(
        docs,
        vec![("role-guidelines-designer".to_owned(), "active".to_owned())]
    );
    let custom_designer_doc: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM knowledge_documents \
         WHERE project_id = $1 AND stable_key = 'role-guidelines-designer'",
    )
    .bind(customized)
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!(custom_designer_doc, 1);
    assert_eq!(
        CURATOR_STABLE_KEYS
            .iter()
            .filter(|key| **key != "role-guidelines-designer")
            .count(),
        5
    );

    // Knowledge constraint accepts designer and still rejects unknown role keys.
    let designer_doc = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO knowledge_documents ( \
            id, project_id, stable_key, scope, role_key, status, origin, title, body, \
            content_bytes, content_hash, created_by \
         ) VALUES ($1, $2, 'custom-designer-doc', 'role', 'designer', 'proposed', 'proposal', \
                   'Designer note', 'Proposed designer guidance.', 27, $3, $4)",
    )
    .bind(designer_doc)
    .bind(untouched)
    .bind(format!("sha256:{}", "b".repeat(64)))
    .bind(account)
    .execute(pool)
    .await
    .expect("designer role knowledge accepted");
    let bad_doc = sqlx::query(
        "INSERT INTO knowledge_documents ( \
            id, project_id, stable_key, scope, role_key, status, origin, title, body, \
            content_bytes, content_hash, created_by \
         ) VALUES ($1, $2, 'bad-doc', 'role', 'tester', 'proposed', 'proposal', \
                   'Bad note', 'Rejected role.', 12, $3, $4)",
    )
    .bind(Uuid::now_v7())
    .bind(untouched)
    .bind(format!("sha256:{}", "c".repeat(64)))
    .bind(account)
    .execute(pool)
    .await;
    assert!(
        bad_doc.is_err(),
        "unknown the role key must be rejected by DB"
    );

    // Rerunning 0049 is idempotent: no duplicate roles/docs/agents or changed customization.
    sqlx::raw_sql(migration)
        .execute(pool)
        .await
        .expect("rerun 0049 migration");
    let aria_count: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM agent_instances \
         WHERE project_id = $1 AND role_key = 'orchestrator' AND system_managed",
    )
    .bind(untouched)
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!(aria_count, 1);
    let saturated_aria_count: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM agent_instances \
         WHERE project_id = $1 AND role_key = 'orchestrator' AND system_managed",
    )
    .bind(saturated)
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!(saturated_aria_count, 1);
    let designer_docs: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM knowledge_documents \
         WHERE project_id = $1 AND stable_key = 'role-guidelines-designer'",
    )
    .bind(untouched)
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!(designer_docs, 1);
    let custom_agent_after: (String, String, String) =
        sqlx::query_as("SELECT name, role_key, status FROM agent_instances WHERE id = $1")
            .bind(custom_nova)
            .fetch_one(pool)
            .await
            .expect("custom agent after rerun");
    assert_eq!(
        custom_agent_after,
        (
            "Nova Custom".to_owned(),
            "programmer".to_owned(),
            "disabled".to_owned()
        )
    );

    db.cleanup().await.expect("cleanup");
}

#[tokio::test]
async fn roster_bootstrap_creates_orchestrator_when_maximum_desk_index_is_occupied() {
    let Some(db) = migrated_test_db_or_skip("p910_roster_max_desk").await else {
        return;
    };
    let app = TestApp::new(&db, dt("2026-08-01T10:00:00.000Z"));
    let owner = seed_account(&app.pool, "p910-roster-desk@example.test", "owner").await;
    let project = seed_project(
        &app.pool,
        "roster-desk-project",
        "Roster Desk Project",
        owner,
    )
    .await;
    add_membership(&app.pool, project, owner, "manager", owner).await;

    let mut tx = app.pool.begin().await.expect("begin tx");
    sqlx::query_scalar::<_, String>(
        "SELECT set_config('atrium.allow_system_orchestrator_cleanup', 'on', true)",
    )
    .fetch_one(&mut *tx)
    .await
    .expect("allow orchestrator cleanup in tx");
    let deleted =
        sqlx::query("DELETE FROM agent_instances WHERE project_id = $1 AND system_managed")
            .bind(project)
            .execute(&mut *tx)
            .await
            .expect("delete system orchestrator");
    assert_eq!(deleted.rows_affected(), 1);
    let programmer_role: Uuid =
        sqlx::query_scalar("SELECT id FROM roles WHERE project_id = $1 AND key = 'programmer'")
            .bind(project)
            .fetch_one(&mut *tx)
            .await
            .expect("programmer role");
    let team_id: Uuid =
        sqlx::query_scalar("SELECT id FROM teams WHERE project_id = $1 AND is_default")
            .bind(project)
            .fetch_one(&mut *tx)
            .await
            .expect("default team");
    sqlx::query(
        "INSERT INTO agent_instances \
         (id, project_id, role_id, role_key, team_id, name, status, desk_index) \
         VALUES ($1, $2, $3, 'programmer', $4, 'Max Desk', 'active', 100000)",
    )
    .bind(Uuid::now_v7())
    .bind(project)
    .bind(programmer_role)
    .bind(team_id)
    .execute(&mut *tx)
    .await
    .expect("occupy maximum desk index");

    ensure_default_project_roster(tx.as_mut(), project, dt("2026-08-01T10:05:00.000Z"))
        .await
        .expect("roster bootstrap creates orchestrator");

    let orchestrators: Vec<(String, bool, Option<i32>)> = sqlx::query_as(
        "SELECT name, system_managed, desk_index FROM agent_instances \
         WHERE project_id = $1 AND role_key = 'orchestrator'",
    )
    .bind(project)
    .fetch_all(&mut *tx)
    .await
    .expect("orchestrators after bootstrap");
    assert_eq!(orchestrators.len(), 1);
    assert_eq!(orchestrators[0].0, "Aria");
    assert!(orchestrators[0].1);
    assert_eq!(orchestrators[0].2, Some(0));
    let max_desk_rows: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM agent_instances \
         WHERE project_id = $1 AND name = 'Max Desk' AND desk_index = 100000",
    )
    .bind(project)
    .fetch_one(&mut *tx)
    .await
    .expect("max desk preserved");
    assert_eq!(max_desk_rows, 1);
    tx.commit().await.expect("commit");

    db.cleanup().await.expect("cleanup");
}
