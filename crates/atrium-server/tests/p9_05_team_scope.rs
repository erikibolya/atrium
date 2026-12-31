//! Hub Team selector: the same viewer and live grants across all three HTTP reads.

mod p7_03_support;
mod support;

use axum::http::{Method, StatusCode};
use p7_03_support::{
    TestApp, TestResponse, add_membership, bearer_headers, create_pat, login, seed_account,
    seed_project, send, send_json,
};
use serde_json::{Value, json};
use support::db::{TestDatabase, migrated_test_db_or_skip};
use time::OffsetDateTime;
use uuid::Uuid;

struct Hub {
    app: TestApp,
    viewer: Uuid,
    project: Uuid,
    other: Uuid,
    foreign: Uuid,
    first: Uuid,
    second: Uuid,
    visible: [Uuid; 2],
    hidden: Uuid,
    outside: Uuid,
}

impl Hub {
    async fn new(db: &TestDatabase) -> Self {
        let app = TestApp::new(db, OffsetDateTime::now_utc());
        let pool = &app.pool;
        let owner = seed_account(pool, "hub-owner@example.test", "owner").await;
        let viewer = seed_account(pool, "hub-viewer@example.test", "member").await;
        let project = seed_project(pool, "hub", "Hub", owner).await;
        let other = seed_project(pool, "outside", "Outside", owner).await;
        // Membership in both projects distinguishes PAT allowlisting from role checks.
        for id in [project, other] {
            add_membership(pool, id, viewer, "viewer", owner).await;
        }
        let default_team = async |id: Uuid| -> Uuid {
            sqlx::query_scalar("SELECT id FROM teams WHERE project_id=$1 AND is_default")
                .bind(id)
                .fetch_one(pool)
                .await
                .unwrap()
        };
        let second = default_team(project).await;
        let foreign = default_team(other).await;
        // The new team sorts before the default; revoking the latter invalidates page two.
        let first = Uuid::now_v7();
        sqlx::query(
            "INSERT INTO teams(id,project_id,name,slug,created_at)
             SELECT $1,project_id,'Hub Alpha','hub-alpha',created_at + interval '1 second'
             FROM teams WHERE id=$2",
        )
        .bind(first)
        .bind(second)
        .execute(pool)
        .await
        .unwrap();
        let session = login(&app, "hub-owner@example.test").await;
        let task = async |id: Uuid, team: Uuid, title: &str| -> Uuid {
            let res = send_json(
                &app,
                Method::POST,
                &format!("/api/v1/projects/{id}/tasks"),
                session.mutation_headers(),
                Some(&json!({"team_id":team,"title":title})),
            )
            .await;
            assert_eq!(res.status, StatusCode::OK, "{}", res.text);
            assert_eq!(res.body["team_id"], json!(team));
            serde_json::from_value(res.body["id"].clone()).unwrap()
        };
        let a = task(project, first, "Alpha one").await;
        let hidden = task(project, second, "Bravo sentinel").await;
        let b = task(project, first, "Alpha two").await;
        let outside = task(other, foreign, "Outside sentinel").await;
        Self {
            app,
            viewer,
            project,
            other,
            foreign,
            first,
            second,
            visible: [a, b],
            hidden,
            outside,
        }
    }

    async fn pat(&self, scopes: &[&str]) -> (String, Uuid) {
        create_pat(
            &self.app.pool,
            self.viewer,
            &[self.project],
            scopes,
            true,
            "Hub viewer",
        )
        .await
    }

    async fn get(&self, token: &str, project: Uuid, path: &str) -> TestResponse {
        let uri = format!("/api/v1/projects/{project}/{path}");
        let res = send(&self.app, Method::GET, &uri, bearer_headers(token), None).await;
        for id in [self.foreign, self.outside] {
            assert!(!res.text.contains(&id.to_string()), "{uri}: {}", res.text);
        }
        assert!(!res.text.contains("Outside sentinel"));
        res
    }

    async fn read(&self, token: &str, path: &str) -> Value {
        let res = self.get(token, self.project, path).await;
        assert_eq!(res.status, StatusCode::OK, "{path}: {}", res.text);
        res.body
    }

    fn alpha_only(&self, body: &Value) {
        let text = body.to_string();
        for id in [self.second, self.hidden] {
            assert!(!text.contains(&id.to_string()), "{text}");
        }
        assert!(!text.contains("Bravo sentinel"));
    }

    async fn alpha_pages(&self, token: &str, filter: &str) -> String {
        let path = format!("board?limit=1{filter}");
        let first = self.read(token, &path).await;
        let cursor = first["next_cursor"].as_str().unwrap();
        let second = self.read(token, &format!("{path}&cursor={cursor}")).await;
        let mut ids = Vec::new();
        for page in [&first, &second] {
            self.alpha_only(page);
            assert_eq!(page["total_count"], 2);
            assert_eq!(page["counts"]["total"], 2);
            assert_eq!(page["items"].as_array().unwrap().len(), 1);
            ids.push(page["items"][0]["id"].clone());
        }
        assert_eq!(first["counts"], second["counts"]);
        assert_eq!(first["has_more"], true);
        assert_eq!(second["has_more"], false);
        assert!(second["next_cursor"].is_null());
        for id in self.visible {
            assert!(ids.contains(&json!(id)));
        }
        cursor.to_owned()
    }
}

#[tokio::test]
async fn viewer_project_and_resource_scopes_do_not_expand_across_projects() {
    let Some(db) = migrated_test_db_or_skip("hub_team_viewer").await else {
        return;
    };
    let hub = Hub::new(&db).await;
    let (token, _) = hub.pat(&["project:read"]).await;
    let first = hub.first;
    assert_eq!(hub.read(&token, "board").await["total_count"], 3);
    assert_eq!(hub.read(&token, "metrics").await["tasks"]["total_tasks"], 3);
    let cursor = hub.alpha_pages(&token, &format!("&team_id={first}")).await;
    for query in [String::new(), format!("&team_id={}", hub.second)] {
        hub.get(
            &token,
            hub.project,
            &format!("board?limit=1&cursor={cursor}{query}"),
        )
        .await
        .assert_error(StatusCode::BAD_REQUEST, "invalid_cursor");
    }
    for path in ["teams", "board", "metrics"] {
        hub.get(&token, hub.other, path)
            .await
            .assert_error(StatusCode::NOT_FOUND, "not_found");
    }
    // A project-wide credential with a foreign filter sees an empty intersection.
    for path in ["board", "metrics"] {
        let body = hub
            .read(&token, &format!("{path}?team_id={}", hub.foreign))
            .await;
        if path == "board" {
            assert_eq!(body["total_count"], 0);
            assert_eq!(body["items"], json!([]));
        } else {
            assert_eq!(body["tasks"]["total_tasks"], 0);
            assert_eq!(body["role_metrics"], json!([]));
        }
    }
    for (scope, allowed, denied) in [
        ("task:read", "board", "metrics"),
        ("run:read", "metrics", "board"),
    ] {
        let (limited, _) = hub.pat(&[scope]).await;
        for path in ["teams".to_owned(), format!("{denied}?team_id={first}")] {
            hub.get(&limited, hub.project, &path)
                .await
                .assert_error(StatusCode::FORBIDDEN, "insufficient_scope");
        }
        let body = hub
            .read(&limited, &format!("{allowed}?team_id={first}"))
            .await;
        hub.alpha_only(&body);
        assert_eq!(
            if allowed == "board" {
                &body["total_count"]
            } else {
                &body["tasks"]["total_tasks"]
            },
            2
        );
    }
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn restricted_viewer_rechecks_team_grants_on_continuation_and_membership_on_every_read() {
    let Some(db) = migrated_test_db_or_skip("hub_team_revoke").await else {
        return;
    };
    let hub = Hub::new(&db).await;
    let (token, id) = hub.pat(&["project:read"]).await;
    let first = hub.first;
    let second = hub.second;
    sqlx::query("INSERT INTO personal_access_token_teams(token_id,team_id) VALUES($1,$2),($1,$3)")
        .bind(id)
        .bind(first)
        .bind(second)
        .execute(&hub.app.pool)
        .await
        .unwrap();
    let teams = hub.read(&token, "teams?limit=1").await;
    assert_eq!(teams["items"].as_array().unwrap().len(), 1);
    assert_eq!(teams["items"][0]["id"], json!(first));
    assert_eq!(teams["items"][0]["counts"]["tasks"], 2);
    assert_eq!(teams["has_more"], true);
    let next = format!(
        "teams?limit=1&cursor={}",
        teams["next_cursor"].as_str().unwrap()
    );
    let last = hub.read(&token, &next).await;
    assert_eq!(last["items"].as_array().unwrap().len(), 1);
    assert_eq!(last["items"][0]["id"], json!(second));
    assert_eq!(last["items"][0]["counts"]["tasks"], 1);
    assert_eq!(last["has_more"], false);
    let board = format!("board?team_id={second}");
    let metrics = format!("metrics?team_id={second}");
    assert_eq!(
        hub.read(&token, &board).await["items"][0]["id"],
        json!(hub.hidden)
    );
    assert_eq!(hub.read(&token, &metrics).await["tasks"]["total_tasks"], 1);

    // Keep one grant: an empty allowlist means unrestricted access within the project.
    let removed =
        sqlx::query("DELETE FROM personal_access_token_teams WHERE token_id=$1 AND team_id=$2")
            .bind(id)
            .bind(second)
            .execute(&hub.app.pool)
            .await
            .unwrap();
    assert_eq!(removed.rows_affected(), 1);
    for (path, count) in [("teams?limit=1", 1), (next.as_str(), 0)] {
        let page = hub.read(&token, path).await;
        hub.alpha_only(&page);
        assert_eq!(page["items"].as_array().unwrap().len(), count);
        assert_eq!(page["has_more"], false);
        assert!(page["next_cursor"].is_null());
    }
    for path in [&board[..], &metrics[..], "metrics"] {
        let denied = hub.get(&token, hub.project, path).await;
        denied.assert_error(StatusCode::NOT_FOUND, "not_found");
        hub.alpha_only(&denied.body);
    }
    hub.alpha_pages(&token, "").await;
    hub.alpha_pages(&token, &format!("&team_id={first}")).await;
    let selected = format!("metrics?team_id={first}");
    let data = hub.read(&token, &selected).await;
    hub.alpha_only(&data);
    assert_eq!(data["tasks"]["total_tasks"], 2);
    let queued: u64 = data["role_metrics"]
        .as_array()
        .unwrap()
        .iter()
        .map(|role| role["queue"]["total"].as_u64().unwrap())
        .sum();
    assert_eq!(queued, 2);
    sqlx::query("DELETE FROM project_memberships WHERE project_id=$1 AND account_id=$2")
        .bind(hub.project)
        .bind(hub.viewer)
        .execute(&hub.app.pool)
        .await
        .unwrap();
    for path in ["teams", &format!("board?team_id={first}"), &selected] {
        hub.get(&token, hub.project, path)
            .await
            .assert_error(StatusCode::NOT_FOUND, "not_found");
    }
    db.cleanup().await.unwrap();
}
