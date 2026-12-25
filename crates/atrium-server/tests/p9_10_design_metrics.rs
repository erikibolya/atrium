//! P9-10 Design Studio metrics read-model tests (real Postgres + HTTP design workflow + metrics).

#![allow(clippy::too_many_lines, clippy::similar_names)]

mod p7_03_support;
mod support;

use atrium_contracts::metrics::{MetricsBucket, MetricsQuery};
use atrium_contracts::time::Timestamp;
use atrium_server::metrics::MetricsService;
use axum::http::{Method, StatusCode};
use serde_json::json;

use p7_03_support::{TestApp, dt, login, seed_account, seed_project, send, send_json};
use support::db::migrated_test_db_or_skip;

#[tokio::test]
async fn design_studio_metrics_count_human_workflow_and_prove_project_isolation() {
    let Some(db) = migrated_test_db_or_skip("p910_design_metrics").await else {
        return;
    };
    let now = dt("2026-12-15T12:35:00.000Z");
    let app = TestApp::new(&db, now);
    let owner = seed_account(&app.pool, "p910-owner@example.test", "owner").await;
    let project = seed_project(&app.pool, "p910-design", "P910 Design", owner).await;
    let other_project = seed_project(&app.pool, "p910-other", "P910 Other", owner).await;
    let session = login(&app, "p910-owner@example.test").await;

    // Create a study and approve its brief (two durable human design rows).
    let created = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{project}/design/studies"),
        session.mutation_headers(),
        Some(&json!({
            "title": "Kitchen redesign",
            "brief": "Warm minimal kitchen with oak cabinets and an island."
        })),
    )
    .await;
    assert_eq!(created.status, StatusCode::OK, "{}", created.text);
    let study_id = created.body["id"].as_str().expect("study id");
    let decided = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{project}/design/studies/{study_id}/decisions"),
        session.mutation_headers(),
        Some(&json!({
            "decision": "approve_brief",
            "feedback": "Approved: keep the oak cabinets and island seating."
        })),
    )
    .await;
    assert_eq!(decided.status, StatusCode::OK, "{}", decided.text);

    // An unapproved second study belongs to another project and must not leak into project metrics.
    let other_created = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{other_project}/design/studies"),
        session.mutation_headers(),
        Some(&json!({ "title": "Other project study", "brief": "Other brief." })),
    )
    .await;
    assert_eq!(
        other_created.status,
        StatusCode::OK,
        "{}",
        other_created.text
    );

    // Read the metrics API with a wide explicit window covering the fixed test clock.
    let metrics = send(
        &app,
        Method::GET,
        &format!(
            "/api/v1/projects/{project}/metrics?from=2026-12-14T12:00:00.000Z&to=2026-12-15T13:00:00.000Z&bucket=hour"
        ),
        session.read_headers(),
        None,
    )
    .await;
    assert_eq!(metrics.status, StatusCode::OK, "{}", metrics.text);
    let design = &metrics.body["design"];
    assert_eq!(design["studies_total"], 1, "{}", metrics.text);
    assert_eq!(design["decisions_total"], 1, "{}", metrics.text);
    assert_eq!(design["approve_brief"], 1, "{}", metrics.text);
    assert_eq!(design["approve_variant"], 0, "{}", metrics.text);
    assert_eq!(design["variants_total"], 0, "{}", metrics.text);
    assert_eq!(design["render_jobs_total"], 0, "{}", metrics.text);

    // Service-level check matches the HTTP view for the same window and isolates the other project.
    let service = MetricsService::new(app.pool.clone());
    let query = MetricsQuery {
        team_id: None,
        from: Some(Timestamp::parse("2026-12-14T12:00:00.000Z").unwrap()),
        to: Some(Timestamp::parse("2026-12-15T13:00:00.000Z").unwrap()),
        bucket: Some(MetricsBucket::Hour),
    };
    let view = service
        .load_project_metrics(project, &query, now)
        .await
        .expect("project metrics");
    assert_eq!(view.design.studies_total, 1);
    assert_eq!(view.design.decisions_total, 1);
    assert_eq!(view.design.approve_brief, 1);
    let other_view = service
        .load_project_metrics(other_project, &query, now)
        .await
        .expect("other project metrics");
    assert_eq!(other_view.design.studies_total, 1);
    assert_eq!(other_view.design.decisions_total, 0);

    let team: uuid::Uuid = sqlx::query_scalar("SELECT id FROM teams WHERE project_id=$1 LIMIT 1")
        .bind(project)
        .fetch_one(&app.pool)
        .await
        .unwrap();
    let filtered = service
        .load_project_metrics(
            project,
            &MetricsQuery {
                team_id: Some(team.into()),
                ..query
            },
            now,
        )
        .await
        .unwrap();
    assert_eq!(filtered.design.studies_total, 0);
    assert_eq!(filtered.design.decisions_total, 0);
}
