//! A project owner using a restricted PAT must see only granted teams, including
//! nested goal summaries and historical model assignments after a task move.
#![allow(clippy::too_many_lines)]

mod p7_03_support;
mod support;

use axum::http::{Method, StatusCode};
use p7_03_support::{
    TestApp, TestResponse, bearer_headers, create_pat, login, seed_account, seed_project, send_json,
};
use serde_json::{Value, json};
use support::db::{TestDatabase, migrated_test_db_or_skip};
use time::OffsetDateTime;
use uuid::Uuid;

#[tokio::test]
async fn project_responses_hide_legacy_credentials_and_retain_safe_ssh_logins() {
    let Some(db) = migrated_test_db_or_skip("team_pat_legacy_url").await else {
        return;
    };
    let f = Fixture::new(&db).await;
    for (url, expected, tool_output) in [
        (
            "https://user:PRIVATE_SENTINEL@host.example.test/org/repo.git",
            Value::Null,
            Value::Null,
        ),
        (
            "https://host.example.test/org/repo.git?ticket=PRIVATE_SENTINEL",
            Value::Null,
            Value::Null,
        ),
        (
            "ssh://git@host.example.test:2222/org/repo.git",
            json!("ssh://git@host.example.test:2222/org/repo.git"),
            json!("ssh://[REDACTED]@host.example.test:2222/org/repo.git"),
        ),
    ] {
        sqlx::query("UPDATE projects SET repository_url=$2 WHERE id=$1")
            .bind(f.project)
            .bind(url)
            .execute(&f.app.pool)
            .await
            .unwrap();
        let rest = f.get(&format!("/api/v1/projects/{}", f.project)).await;
        let projects = f.get("/api/v1/projects").await;
        let mcp = f
            .data("atrium_project_get", json!({"project_id":f.project}))
            .await;
        let mcp_list = f.data("atrium_project_list", json!({})).await;
        let resource = async |uri: String| {
            let res = f
                .request(
                    Method::POST,
                    "/mcp",
                    Some(json!({
                        "jsonrpc":"2.0","id":2,"method":"resources/read","params":{"uri":uri}
                    })),
                )
                .await;
            assert_eq!(res.status, 200);
            assert!(!res.text.contains("PRIVATE_SENTINEL"));
            serde_json::from_str::<Value>(
                res.body["result"]["contents"][0]["text"].as_str().unwrap(),
            )
            .unwrap()
        };
        let one = resource(format!("atrium://projects/{}", f.project)).await;
        let list = resource("atrium://projects".to_owned()).await;
        for project in [&rest, &projects["items"][0], &one, &list[0]] {
            assert_eq!(project["id"], f.project.to_string());
            assert!(!project.to_string().contains("PRIVATE_SENTINEL"));
            assert_eq!(project["repository_url"], expected);
        }
        // MCP tools also apply the general text sanitizer to every string.
        // Keep that protection for SSH usernames, including ordinary `git`.
        for project in [&mcp, &mcp_list["items"][0]] {
            assert_eq!(project["id"], f.project.to_string());
            assert!(!project.to_string().contains("PRIVATE_SENTINEL"));
            assert_eq!(project["repository_url"], tool_output);
        }
    }
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn project_delivery_history_requires_project_scope_even_for_a_team_owner() {
    let Some(db) = migrated_test_db_or_skip("team_pat_delivery").await else {
        return;
    };
    let f = Fixture::new(&db).await;
    let local = format!("/api/v1/tasks/{}/deployments", f.child);
    let other = format!("/api/v1/tasks/{}/deployments", f.hidden_child);
    let project = format!("/api/v1/projects/{}", f.project);
    sqlx::query("UPDATE personal_access_tokens SET scopes=scopes || ARRAY['environment:read','environment:manage'] WHERE id=$1")
        .bind(f.token_id).execute(&f.app.pool).await.unwrap();
    // Deployments are project-wide, including the summary for an allowed task.
    f.denied(Method::GET, &local, None).await;
    f.denied(Method::GET, &other, None).await;
    for path in [
        "environments",
        "environment-secret-bindings",
        "environment-candidates",
    ] {
        f.denied(Method::GET, &format!("{project}/{path}"), None)
            .await;
    }
    let environment = json!({
        "kind":"alpha","slug":"rolling","name":"Rolling",
        "target_branch":"dev","deploy_policy":"auto",
        "provider_config":{"provider":"gitea_actions","base_url":"https://git.example.test","repository":"org/repo"}
    });
    f.denied(
        Method::POST,
        &format!("{project}/environments"),
        Some(environment),
    )
    .await;
    let count: i64 = sqlx::query_scalar("SELECT count(*) FROM environments WHERE project_id=$1")
        .bind(f.project)
        .fetch_one(&f.app.pool)
        .await
        .unwrap();
    assert_eq!(count, 0);
    sqlx::query("UPDATE tasks SET team_id=$2 WHERE id=$1")
        .bind(f.child)
        .bind(f.foreign)
        .execute(&f.app.pool)
        .await
        .unwrap();
    f.denied(Method::GET, &local, None).await;
    sqlx::query("DELETE FROM personal_access_token_teams WHERE token_id=$1")
        .bind(f.token_id)
        .execute(&f.app.pool)
        .await
        .unwrap();
    let granted = f.request(Method::GET, &local, None).await;
    assert_eq!(granted.status, StatusCode::OK);
    assert_eq!(granted.body["task_id"], f.child.to_string());
    assert_eq!(
        f.get(&format!("{project}/environments")).await["items"],
        json!([])
    );
    db.cleanup().await.unwrap();
}

struct Fixture {
    app: TestApp,
    project: Uuid,
    local: Uuid,
    foreign: Uuid,
    token: String,
    token_id: Uuid,
    root: Uuid,
    child: Uuid,
    hidden: Uuid,
    hidden_child: Uuid,
    linked: Uuid,
}

impl Fixture {
    async fn new(db: &TestDatabase) -> Self {
        let now = OffsetDateTime::now_utc();
        let app = TestApp::new(db, now);
        let pool = &app.pool;
        let account = seed_account(pool, "team-scope@example.test", "owner").await;
        let project = seed_project(pool, "team-pat", "Team restriction", account).await;
        let session = login(&app, "team-scope@example.test").await;
        let foreign: Uuid =
            sqlx::query_scalar("SELECT id FROM teams WHERE project_id=$1 AND is_default")
                .bind(project)
                .fetch_one(pool)
                .await
                .unwrap();
        let local = Uuid::now_v7();
        sqlx::query(
            "INSERT INTO teams (id,project_id,name,slug) VALUES ($1,$2,'Visible','visible')",
        )
        .bind(local)
        .bind(project)
        .execute(pool)
        .await
        .unwrap();
        let (token, token_id) = create_pat(
            pool,
            account,
            &[project],
            &[
                "project:read",
                "project:write",
                "task:read",
                "task:write",
                "task:queue",
                "task:review",
                "run:read",
                "run:cancel",
                "knowledge:read",
                "knowledge:propose",
                "events:read",
            ],
            false,
            "Team owner",
        )
        .await;
        sqlx::query(
            "INSERT INTO personal_access_token_teams(token_id,team_id,created_at) VALUES($1,$2,$3)",
        )
        .bind(token_id)
        .bind(local)
        .bind(now)
        .execute(pool)
        .await
        .unwrap();
        let url = format!("/api/v1/projects/{project}/tasks");
        let create = async |body: Value| {
            let res = send_json(
                &app,
                Method::POST,
                &url,
                session.mutation_headers(),
                Some(&body),
            )
            .await;
            assert_eq!(res.status, 200, "{}", res.text);
            Uuid::parse_str(res.body["id"].as_str().unwrap()).unwrap()
        };
        let hidden = create(json!({"title":"Other team goal","team_id":foreign})).await;
        let root = create(json!({"title":"Visible goal","team_id":local})).await;
        let hidden_child =
            create(json!({"title":"Other team child","team_id":foreign,"parent_id":root})).await;
        let child = create(json!({"title":"Visible child","team_id":local,"parent_id":root})).await;
        let linked = create(
            json!({"title":"Visible linked","team_id":local,"parent_id":hidden,
            "depends_on_task_ids":[hidden_child, child]}),
        )
        .await;
        Self {
            app,
            project,
            local,
            foreign,
            token,
            token_id,
            root,
            child,
            hidden,
            hidden_child,
            linked,
        }
    }

    async fn request(&self, method: Method, path: &str, body: Option<Value>) -> TestResponse {
        send_json(
            &self.app,
            method,
            path,
            bearer_headers(&self.token),
            body.as_ref(),
        )
        .await
    }
    async fn get(&self, path: &str) -> Value {
        let res = self.request(Method::GET, path, None).await;
        assert_eq!(res.status, 200, "{path}: {}", res.text);
        self.assert_visible(&res.text);
        res.body
    }
    async fn denied(&self, method: Method, path: &str, body: Option<Value>) {
        let res = self.request(method, path, body).await;
        assert_eq!(res.status, StatusCode::NOT_FOUND, "{path}: {}", res.text);
        self.assert_visible(&res.text);
    }
    async fn call(&self, name: &str, args: Value) -> TestResponse {
        self.request(
            Method::POST,
            "/mcp",
            Some(json!({"jsonrpc":"2.0","id":1,"method":"tools/call",
            "params":{"name":name,"arguments":args}})),
        )
        .await
    }
    async fn data(&self, name: &str, args: Value) -> Value {
        let res = self.call(name, args).await;
        assert_eq!(res.status, 200, "{name}: {}", res.text);
        assert_eq!(res.body["result"]["isError"], false, "{name}: {}", res.text);
        self.assert_visible(&res.text);
        res.body["result"]["structuredContent"]["data"].clone()
    }
    async fn hidden_tool(&self, name: &str, args: Value) {
        let res = self.call(name, args).await;
        assert!(
            res.status == StatusCode::NOT_FOUND || res.body["result"]["isError"] == true,
            "{name}: {}",
            res.text
        );
        self.assert_visible(&res.text);
    }
    fn assert_visible(&self, text: &str) {
        for id in [self.hidden, self.hidden_child, self.foreign] {
            assert!(
                !text.contains(&id.to_string()),
                "disclosed another team or task: {id}"
            );
        }
        assert!(!text.contains("Other team"));
    }
}

#[tokio::test]
async fn project_pages_filter_before_limits_for_team_credentials() {
    let Some(db) = migrated_test_db_or_skip("team-project-page").await else {
        return;
    };
    let f = Fixture::new(&db).await;
    let owner: Uuid =
        sqlx::query_scalar("SELECT account_id FROM personal_access_tokens WHERE id=$1")
            .bind(f.token_id)
            .fetch_one(&f.app.pool)
            .await
            .unwrap();
    let hidden = seed_project(&f.app.pool, "outside", "Other team project", owner).await;
    sqlx::query("UPDATE projects SET created_at=now()+interval '1 minute' WHERE id=$1")
        .bind(hidden)
        .execute(&f.app.pool)
        .await
        .unwrap();
    let expected = f.data("atrium_project_list", json!({"limit":1})).await;
    let rest = f.get("/api/v1/projects?limit=1").await;
    for page in [expected, rest] {
        assert_eq!(page["items"][0]["id"], f.project.to_string());
        assert_eq!(page["has_more"], false);
        assert!(page["next_cursor"].is_null());
    }
}

#[tokio::test]
async fn deleting_a_team_cannot_widen_credentials_or_erase_a_run_assignment() {
    let Some(db) = migrated_test_db_or_skip("team-delete-scope").await else {
        return;
    };
    let f = Fixture::new(&db).await;
    let pool = &f.app.pool;
    let session = login(&f.app, "team-scope@example.test").await;
    let team = Uuid::now_v7();
    sqlx::query("INSERT INTO teams (id,project_id,name,slug) VALUES($1,$2,'Isolated','isolated')")
        .bind(team)
        .bind(f.project)
        .execute(pool)
        .await
        .unwrap();
    let path = format!("/api/v1/projects/{}/teams/{team}", f.project);
    let delete = || async {
        send_json(
            &f.app,
            Method::DELETE,
            &path,
            session.mutation_headers(),
            Some(&json!({"confirmation":"Isolated"})),
        )
        .await
    };
    sqlx::query("UPDATE personal_access_token_teams SET team_id=$2 WHERE token_id=$1")
        .bind(f.token_id)
        .bind(team)
        .execute(pool)
        .await
        .unwrap();
    assert_eq!(delete().await.status, StatusCode::CONFLICT);
    f.denied(Method::GET, &format!("/api/v1/tasks/{}", f.child), None)
        .await;
    sqlx::query("UPDATE personal_access_token_teams SET team_id=$2 WHERE token_id=$1")
        .bind(f.token_id)
        .bind(f.local)
        .execute(pool)
        .await
        .unwrap();
    let owner: Uuid =
        sqlx::query_scalar("SELECT account_id FROM personal_access_tokens WHERE id=$1")
            .bind(f.token_id)
            .fetch_one(pool)
            .await
            .unwrap();
    let (_, agent) =
        p7_03_support::create_agent_token(pool, owner, &[f.project], &["worker:claim"], None).await;
    sqlx::query("INSERT INTO agent_token_teams(token_id,team_id) VALUES($1,$2)")
        .bind(agent)
        .bind(team)
        .execute(pool)
        .await
        .unwrap();
    assert_eq!(delete().await.status, StatusCode::CONFLICT);
    sqlx::query("UPDATE agent_tokens SET revoked_at=now() WHERE id=$1")
        .bind(agent)
        .execute(pool)
        .await
        .unwrap();
    let run = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO runs (id,task_id,attempt_number,status,reviewer_team_id)
        VALUES($1,$2,1,'failed',$3)",
    )
    .bind(run)
    .bind(f.child)
    .bind(team)
    .execute(pool)
    .await
    .unwrap();
    assert_eq!(delete().await.status, StatusCode::CONFLICT);
    f.denied(Method::GET, &format!("/api/v1/runs/{run}"), None)
        .await;
    let reviewer: Uuid = sqlx::query_scalar("SELECT reviewer_team_id FROM runs WHERE id=$1")
        .bind(run)
        .fetch_one(pool)
        .await
        .unwrap();
    assert_eq!(reviewer, team);
}

#[tokio::test]
async fn board_and_children_filter_before_counts_expansion_and_pagination() {
    let Some(db) = migrated_test_db_or_skip("team-board").await else {
        return;
    };
    let f = Fixture::new(&db).await;
    let path = format!("/api/v1/projects/{}/board", f.project);
    let board = f.get(&format!("{path}?expanded={}", f.root)).await;
    let card = board["items"]
        .as_array()
        .unwrap()
        .iter()
        .find(|row| row["id"] == f.root.to_string())
        .unwrap();
    assert_eq!(card["child_count"], 1);
    assert_eq!(card["children"][0]["id"], f.child.to_string());
    let linked = board["items"]
        .as_array()
        .unwrap()
        .iter()
        .find(|row| row["id"] == json!(f.linked))
        .unwrap();
    assert_eq!(
        linked["pending_dependency_count"], 1,
        "the second dependency belongs to another team"
    );
    let page = f
        .get(&format!("/api/v1/tasks/{}/children?limit=1", f.root))
        .await;
    assert_eq!(page["total_count"], 1);
    assert_eq!(page["has_more"], false);
    assert_eq!(page["items"][0]["id"], f.child.to_string());
    f.denied(
        Method::GET,
        &format!("/api/v1/tasks/{}/children", f.hidden),
        None,
    )
    .await;
    f.denied(Method::GET, &format!("{path}?team_id={}", f.foreign), None)
        .await;
    let projection = f
        .data("atrium_get_board", json!({"project_id":f.project}))
        .await;
    assert_eq!(projection["counts"], board["counts"]);
    assert_eq!(projection["total_count"], board["total_count"]);
}

#[tokio::test]
async fn task_links_are_filtered_without_changing_dependencies_or_access_to_the_local_task() {
    let Some(db) = migrated_test_db_or_skip("team-links").await else {
        return;
    };
    let f = Fixture::new(&db).await;
    let tasks = format!("/api/v1/projects/{}/tasks", f.project);
    let item = f.get(&format!("/api/v1/tasks/{}", f.linked)).await;
    assert!(item["parent_id"].is_null());
    assert_eq!(item["depends_on_task_ids"], json!([f.child]));
    let page = f.get(&format!("{tasks}?limit=3")).await;
    assert_eq!(page["items"].as_array().unwrap().len(), 3);
    assert_eq!(page["has_more"], false);
    f.denied(
        Method::GET,
        &format!("{tasks}?parent_id={}", f.hidden),
        None,
    )
    .await;
    let count: i64 = sqlx::query_scalar("SELECT count(*) FROM task_dependencies WHERE task_id=$1")
        .bind(f.linked)
        .fetch_one(&f.app.pool)
        .await
        .unwrap();
    assert_eq!(count, 2);
}

#[tokio::test]
async fn mcp_task_views_queue_and_transitions_follow_the_same_grant() {
    let Some(db) = migrated_test_db_or_skip("team-task-mcp").await else {
        return;
    };
    let f = Fixture::new(&db).await;
    let project = f.project;
    let page = f
        .data("atrium_task_list", json!({"project_id":project,"limit":3}))
        .await;
    assert_eq!(page["items"].as_array().unwrap().len(), 3);
    assert_eq!(page["has_more"], false);
    let goal = f
        .data(
            "atrium_task_get",
            json!({"task_id":f.root,"children_limit":1}),
        )
        .await;
    assert_eq!(goal["goal"]["child_count"], 1);
    assert_eq!(goal["children_has_more"], false);
    assert_eq!(goal["children"][0]["id"], f.child.to_string());
    let link = f.data("atrium_task_get", json!({"task_id":f.linked})).await;
    assert!(link["parent"].is_null());
    assert!(link["task"]["parent_id"].is_null());
    assert_eq!(link["task"]["depends_on_task_ids"], json!([f.child]));
    for tool in [
        "atrium_task_get",
        "atrium_get_task_status",
        "atrium_list_task_transitions",
        "atrium_run_list",
    ] {
        f.hidden_tool(tool, json!({"task_id":f.hidden})).await;
    }
    f.hidden_tool(
        "atrium_task_list",
        json!({"project_id":project,"parent_id":f.hidden}),
    )
    .await;
    let session = login(&f.app, "team-scope@example.test").await;
    for task in [f.hidden_child, f.child] {
        let res = send_json(
            &f.app,
            Method::POST,
            &format!("/api/v1/tasks/{task}/queue"),
            session.mutation_headers(),
            Some(&json!({})),
        )
        .await;
        assert_eq!(res.status, 200, "{}", res.text);
    }
    let queue = f
        .data("atrium_queue_get", json!({"project_id":project,"limit":1}))
        .await;
    assert_eq!(queue["counts"]["queued_commands"], 1);
    assert_eq!(queue["queued_commands"][0]["task_id"], f.child.to_string());
    assert_eq!(queue["ready_tasks"][0]["id"], f.child.to_string());
    let events = f
        .data(
            "atrium_task_transitions_list",
            json!({"project_id":project}),
        )
        .await;
    assert!(
        events["items"]
            .as_array()
            .unwrap()
            .iter()
            .any(|e| e["task_id"] == f.child.to_string())
    );
    f.hidden_tool("atrium_get_loop", json!({"project_id":project}))
        .await;
}

#[tokio::test]
async fn project_only_feedback_and_recovery_require_a_project_grant_even_for_local_tasks() {
    let Some(db) = migrated_test_db_or_skip("team-feedback-write").await else {
        return;
    };
    let f = Fixture::new(&db).await;
    let foreign = format!("/api/v1/tasks/{}", f.hidden_child);
    let patch = json!({"retry_guidance":"Check the local test."});
    f.denied(
        Method::PATCH,
        &format!("{foreign}/feedback"),
        Some(patch.clone()),
    )
    .await;
    f.denied(
        Method::POST,
        &format!("{foreign}/split"),
        Some(json!({"children":[{"key":"extra","title":"Child"}]})),
    )
    .await;
    sqlx::query("UPDATE tasks SET status='blocked' WHERE id=$1")
        .bind(f.hidden_child)
        .execute(&f.app.pool)
        .await
        .unwrap();
    f.denied(Method::POST, &format!("{foreign}/unblock"), Some(json!({})))
        .await;
    let untouched: bool = sqlx::query_scalar(
        "SELECT status='blocked' AND retry_guidance IS NULL AND attempts_used=0
         AND NOT EXISTS(SELECT FROM tasks WHERE parent_id=$1)
         AND NOT EXISTS(SELECT FROM worker_commands WHERE task_id=$1)
         AND NOT EXISTS(SELECT FROM budget_reservations WHERE task_id=$1)
         FROM tasks WHERE id=$1",
    )
    .bind(f.hidden_child)
    .fetch_one(&f.app.pool)
    .await
    .unwrap();
    assert!(untouched);
    // These endpoints can expose the whole review history, dependants and
    // parent goal. The team-aware task endpoint remains available.
    let local = format!("/api/v1/tasks/{}", f.linked);
    f.denied(Method::GET, &format!("{local}/feedback"), None)
        .await;
    f.denied(Method::PATCH, &format!("{local}/feedback"), Some(patch))
        .await;
    f.denied(Method::POST, &format!("{local}/unblock"), Some(json!({})))
        .await;
    let view = f.get(&local).await;
    assert!(view["retry_guidance"].is_null());
    assert_eq!(view["depends_on_task_ids"], json!([f.child]));
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn a_team_grant_cannot_replay_an_owners_project_split() {
    let Some(db) = migrated_test_db_or_skip("team-split-replay").await else {
        return;
    };
    let f = Fixture::new(&db).await;
    let path = format!("/api/v1/tasks/{}/split", f.child);
    let body = json!({"children":[{"key":"work","title":"Local follow-up"}]});
    let session = login(&f.app, "team-scope@example.test").await;
    let split = async |mut headers: axum::http::HeaderMap| {
        headers.insert("idempotency-key", "split-team".parse().unwrap());
        send_json(&f.app, Method::POST, &path, headers, Some(&body)).await
    };
    let created = split(session.mutation_headers()).await;
    assert_eq!(created.status, 200, "{}", created.text);
    f.assert_visible(&created.text);
    let child: Uuid = sqlx::query_scalar(
        "UPDATE tasks SET team_id=$2 WHERE parent_id=$1 AND team_id=$3 RETURNING id",
    )
    .bind(f.child)
    .bind(f.foreign)
    .bind(f.local)
    .fetch_one(&f.app.pool)
    .await
    .unwrap();
    let replay = split(bearer_headers(&f.token)).await;
    assert_eq!(replay.status, 404);
    assert!(!replay.text.contains(&child.to_string()));
    let ids: Vec<Uuid> = sqlx::query_scalar("SELECT id FROM tasks WHERE parent_id=$1")
        .bind(f.child)
        .fetch_all(&f.app.pool)
        .await
        .unwrap();
    assert_eq!(ids, [child]);
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn run_history_evidence_and_events_require_current_and_both_historical_teams() {
    let Some(db) = migrated_test_db_or_skip("team-run-history").await else {
        return;
    };
    let f = Fixture::new(&db).await;
    let pool = &f.app.pool;
    let run = async |task, attempt: i32, agent, reviewer| {
        let id = Uuid::now_v7();
        sqlx::query("INSERT INTO runs (id,task_id,attempt_number,status,agent_team_id,reviewer_team_id,created_at)
            VALUES ($1,$2,$3,'succeeded',$4,$5,now()+$3 * interval '1 second')")
            .bind(id).bind(task).bind(attempt).bind(agent).bind(reviewer).execute(pool).await.unwrap();
        id
    };
    let allowed = run(f.child, 1, f.local, f.local).await;
    let hidden = [
        run(f.child, 2, f.foreign, f.local).await,
        run(f.child, 3, f.local, f.foreign).await,
        run(f.hidden_child, 4, f.local, f.local).await,
    ];
    for (number, id) in [allowed, hidden[0], hidden[1], hidden[2]]
        .into_iter()
        .enumerate()
    {
        let label = if id == allowed { "Local" } else { "Other team" };
        let result = json!({"result":{"verify":{
            "command":"verify.sh", "exit_code":0, "output":format!("{label} receipt {number}"),
            "duration_ms":100 + number, "timed_out":false, "output_truncated":false
        }}});
        sqlx::query(
            "INSERT INTO worker_commands (id,project_id,task_id,run_id,kind,status,idempotency_key,result)
             SELECT $1,$2,task_id,id,'run_task','completed',$3,$4 FROM runs WHERE id=$5"
        )
        .bind(Uuid::now_v7())
        .bind(f.project)
        .bind(format!("team-verify:{id}"))
        .bind(result)
        .bind(id)
        .execute(pool)
        .await
        .unwrap();
    }
    for (offset, id) in [(1, allowed), (2, hidden[0]), (3, hidden[1])] {
        sqlx::query(
            "INSERT INTO review_decisions(id,task_id,run_id,source,verdict,created_at)
            VALUES($1,$2,$3,'system','approve',now()+$4 * interval '1 second')",
        )
        .bind(Uuid::now_v7())
        .bind(f.child)
        .bind(id)
        .bind(offset)
        .execute(pool)
        .await
        .unwrap();
    }
    f.denied(
        Method::GET,
        &format!("/api/v1/tasks/{}/feedback?limit=1", f.child),
        None,
    )
    .await;
    let project = format!("/api/v1/projects/{}/runs", f.project);
    for path in [
        format!("{project}?limit=1"),
        format!("/api/v1/tasks/{}/runs?limit=1", f.child),
    ] {
        let page = f.get(&path).await;
        assert_eq!(page["items"][0]["id"], allowed.to_string());
        assert_eq!(page["items"][0]["verify_output"], "Local receipt 0");
        assert_eq!(page["items"][0]["verify_duration_ms"], 100);
        assert_eq!(page["has_more"], false);
    }
    f.denied(
        Method::GET,
        &format!("{project}?task_id={}", f.hidden_child),
        None,
    )
    .await;
    for input in [
        json!({"project_id":f.project,"limit":1}),
        json!({"task_id":f.child,"limit":1}),
    ] {
        let page = f.data("atrium_run_list", input).await;
        assert_eq!(page["items"][0]["id"], allowed.to_string());
        assert_eq!(page["items"][0]["verify_output"], "Local receipt 0");
        assert_eq!(page["items"][0]["verify_duration_ms"], 100);
        assert_eq!(page["has_more"], false);
    }
    for suffix in ["", "/evidence", "/events"] {
        f.get(&format!("/api/v1/runs/{allowed}{suffix}")).await;
        for id in hidden {
            f.denied(Method::GET, &format!("/api/v1/runs/{id}{suffix}"), None)
                .await;
        }
    }
    for tool in [
        "atrium_get_run",
        "atrium_run_evidence_get",
        "atrium_run_events_list",
    ] {
        f.data(tool, json!({"run_id":allowed})).await;
        for id in hidden {
            f.hidden_tool(tool, json!({"run_id":id})).await;
        }
    }
    sqlx::query(
        "INSERT INTO personal_access_token_teams(token_id,team_id,created_at) VALUES ($1,$2,now())",
    )
    .bind(f.token_id)
    .bind(f.foreign)
    .execute(pool)
    .await
    .unwrap();
    let both = f.request(Method::GET, &project, None).await;
    assert_eq!(both.status, 200);
    assert_eq!(both.body["items"].as_array().unwrap().len(), 4);
    let mut path = format!("{project}?limit=2");
    for page in [0, 1] {
        let result = f.request(Method::GET, &path, None).await;
        assert_eq!(result.status, 200);
        assert_eq!(result.body["has_more"], page == 0);
        let rows = result.body["items"].as_array().unwrap();
        assert_eq!(rows.len(), 2);
        for (offset, row) in rows.iter().enumerate() {
            let number = 3 - (page * 2 + offset);
            let label = if number == 0 { "Local" } else { "Other team" };
            assert_eq!(row["verify_duration_ms"], 100 + number);
            assert_eq!(row["verify_output"], format!("{label} receipt {number}"));
        }
        if page == 0 {
            let cursor = result.body["next_cursor"].as_str().unwrap();
            path = format!("{project}?limit=2&cursor={cursor}");
        } else {
            assert!(result.body["next_cursor"].is_null());
        }
    }
    assert_eq!(
        f.request(
            Method::GET,
            &format!("/api/v1/runs/{}/evidence", hidden[1]),
            None
        )
        .await
        .status,
        200
    );
}

#[tokio::test]
async fn run_escalation_does_not_reference_an_inaccessible_trigger() {
    let Some(db) = migrated_test_db_or_skip("team-escalation").await else {
        return;
    };
    let f = Fixture::new(&db).await;
    let pool = &f.app.pool;
    let previous = Uuid::now_v7();
    let current = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO runs (id,task_id,attempt_number,status,agent_team_id,reviewer_team_id)
        VALUES ($1,$2,1,'failed',$3,$4), ($5,$2,2,'running',$3,$3)",
    )
    .bind(previous)
    .bind(f.child)
    .bind(f.local)
    .bind(f.foreign)
    .bind(current)
    .execute(pool)
    .await
    .unwrap();
    sqlx::query(
        "UPDATE runs SET escalation_trigger_run_id=$2, escalation_reason='retry',
        escalation_model='example/stronger', escalation_hypothesis='Previous team hypothesis'
        WHERE id=$1",
    )
    .bind(current)
    .bind(previous)
    .execute(pool)
    .await
    .unwrap();
    let views = || async {
        let project_runs = f
            .request(
                Method::GET,
                &format!("/api/v1/projects/{}/runs", f.project),
                None,
            )
            .await;
        let task_runs = f
            .request(
                Method::GET,
                &format!("/api/v1/tasks/{}/runs", f.child),
                None,
            )
            .await;
        let detail = f
            .request(Method::GET, &format!("/api/v1/runs/{current}"), None)
            .await;
        let list = f
            .call("atrium_run_list", json!({"project_id":f.project}))
            .await;
        let get = f.call("atrium_get_run", json!({"run_id":current})).await;
        for result in [&project_runs, &task_runs, &detail, &list, &get] {
            assert_eq!(result.status, StatusCode::OK, "{}", result.text);
        }
        [
            project_runs.body["items"][0].clone(),
            task_runs.body["items"][0].clone(),
            detail.body["run"].clone(),
            list.body["result"]["structuredContent"]["data"]["items"][0].clone(),
            get.body["result"]["structuredContent"]["data"].clone(),
        ]
    };
    for view in views().await {
        assert_eq!(view["id"], current.to_string());
        assert!(view["escalation"].is_null(), "{}", view["escalation"]);
    }
    let cancelled = f
        .request(
            Method::POST,
            &format!("/api/v1/runs/{current}/cancel"),
            Some(json!({})),
        )
        .await;
    assert_eq!(cancelled.status, StatusCode::OK);
    assert!(cancelled.body["run"]["escalation"].is_null());
    sqlx::query("INSERT INTO personal_access_token_teams(token_id,team_id) VALUES($1,$2)")
        .bind(f.token_id)
        .bind(f.foreign)
        .execute(pool)
        .await
        .unwrap();
    for view in views().await {
        assert_eq!(view["escalation"]["trigger_run_id"], previous.to_string());
        assert_eq!(view["escalation"]["hypothesis"], "Previous team hypothesis");
    }
}

#[tokio::test]
async fn metrics_exclude_previous_team_work_until_both_assignments_are_granted() {
    let Some(db) = migrated_test_db_or_skip("team-moved-metrics").await else {
        return;
    };
    let f = Fixture::new(&db).await;
    let pool = &f.app.pool;
    for (attempt, agent, reviewer) in [
        (1_i32, f.local, f.local),
        (2, f.foreign, f.local),
        (3, f.local, f.foreign),
    ] {
        let run = Uuid::now_v7();
        sqlx::query("INSERT INTO runs (id,task_id,attempt_number,status,agent_team_id,reviewer_team_id,
                    failure_class,failure_reason,created_at,started_at,finished_at)
             VALUES ($1,$2,$3,'failed',$4,$5,'task_attributable','verify_failed',
                     now()-interval '3 minutes',now()-interval '2 minutes',now()-interval '1 minute')")
            .bind(run).bind(f.child).bind(attempt).bind(agent).bind(reviewer).execute(pool).await.unwrap();
        sqlx::query(
            "INSERT INTO review_decisions(id,task_id,run_id,source,verdict,created_at)
             VALUES($1,$2,$3,'system','reject',now()-interval '1 minute')",
        )
        .bind(Uuid::now_v7())
        .bind(f.child)
        .bind(run)
        .execute(pool)
        .await
        .unwrap();
        sqlx::query("INSERT INTO spend_ledger(id,project_id,task_id,run_id,source,idempotency_key,bucket_date,cost_micros,occurred_at,attempt)
             VALUES($1,$2,$3,$4,'reviewer',$5,current_date,7,now()-interval '1 minute',$6)")
            .bind(Uuid::now_v7()).bind(f.project).bind(f.child).bind(run).bind(format!("bill-{attempt}"))
            .bind(attempt)
            .execute(pool).await.unwrap();
    }
    let path = format!("/api/v1/projects/{}/metrics?team_id={}", f.project, f.local);
    for count in [1_u64, 3] {
        if count == 3 {
            sqlx::query("INSERT INTO personal_access_token_teams(token_id,team_id,created_at) VALUES($1,$2,now())")
                .bind(f.token_id).bind(f.foreign).execute(pool).await.unwrap();
        }
        let data = f.get(&path).await;
        assert_eq!(data["runs"]["total_runs"], count);
        assert_eq!(data["runs"]["by_status"]["failed"], count);
        assert_eq!(data["reviews"]["total_decisions"], count);
        assert_eq!(data["failures"]["classified_failures"], count);
        assert_eq!(data["cost"]["cost_micros"], count * 7);
        for field in ["runs_started", "runs_finished", "runs_failed"] {
            let total: u64 = data["throughput"]
                .as_array()
                .unwrap()
                .iter()
                .map(|b| b[field].as_u64().unwrap())
                .sum();
            assert_eq!(total, count, "{field}");
        }
        let roles: u64 = data["role_metrics"]
            .as_array()
            .unwrap()
            .iter()
            .map(|r| r["runs"]["total"].as_u64().unwrap())
            .sum();
        assert_eq!(roles, count);
    }
}

#[tokio::test]
async fn run_cancel_rechecks_the_assignment_after_waiting_for_a_run_lock() {
    check_concurrent_run_change("cancel", json!({})).await;
}

#[tokio::test]
async fn run_review_rechecks_the_assignment_after_waiting_for_a_run_lock() {
    check_concurrent_run_change(
        "review",
        json!({"decision":"reject","feedback":"Check the saved state."}),
    )
    .await;
}

async fn check_concurrent_run_change(action: &str, body: Value) {
    let Some(db) = migrated_test_db_or_skip(&format!("team-run-{action}")).await else {
        return;
    };
    let f = Fixture::new(&db).await;
    let pool = &f.app.pool;
    let run = Uuid::now_v7();
    let url = format!("/api/v1/runs/{run}/{action}");
    sqlx::query("UPDATE tasks SET status='review' WHERE id=$1")
        .bind(f.child)
        .execute(pool)
        .await
        .unwrap();
    sqlx::query(
        "INSERT INTO runs (id,task_id,attempt_number,status,agent_team_id,reviewer_team_id)
        VALUES ($1,$2,1,'waiting_for_approval',$3,$3)",
    )
    .bind(run)
    .bind(f.child)
    .bind(f.local)
    .execute(pool)
    .await
    .unwrap();
    let mut moving = pool.begin().await.unwrap();
    sqlx::query("UPDATE runs SET reviewer_team_id=$2 WHERE id=$1")
        .bind(run)
        .bind(f.foreign)
        .execute(moving.as_mut())
        .await
        .unwrap();
    let (response, ()) = tokio::join!(f.request(Method::POST, &url, Some(body.clone())), async {
        support::db::wait_for_lock_wait(
            pool,
            "SELECT id, task_id, attempt_number, worker_id",
            Some(false),
            "run assignment lock",
        )
        .await;
        moving.commit().await.unwrap();
    });
    assert_eq!(response.status, 404);
    let persisted: (String, String, i64) = sqlx::query_as(
        "SELECT t.status,r.status,(SELECT count(*) FROM review_decisions WHERE run_id=r.id)
            FROM runs r JOIN tasks t ON t.id=r.task_id WHERE r.id=$1",
    )
    .bind(run)
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!(
        persisted,
        ("review".into(), "waiting_for_approval".into(), 0)
    );
    sqlx::query(
        "INSERT INTO personal_access_token_teams(token_id,team_id,created_at) VALUES($1,$2,now())",
    )
    .bind(f.token_id)
    .bind(f.foreign)
    .execute(pool)
    .await
    .unwrap();
    let allowed = f.request(Method::POST, &url, Some(body)).await;
    assert_eq!(allowed.status, StatusCode::OK, "{}", allowed.text);
    let final_status: String = sqlx::query_scalar("SELECT status FROM runs WHERE id=$1")
        .bind(run)
        .fetch_one(pool)
        .await
        .unwrap();
    assert_eq!(
        final_status,
        if action == "cancel" {
            "cancelled"
        } else {
            "failed"
        }
    );
}

#[tokio::test]
async fn assigning_dependencies_cannot_race_a_change_of_prerequisite_owner() {
    let Some(db) = migrated_test_db_or_skip("team-link-move").await else {
        return;
    };
    let f = Fixture::new(&db).await;
    let pool = &f.app.pool;
    let mut moving = pool.begin().await.unwrap();
    sqlx::query("UPDATE tasks SET team_id=$2 WHERE id=$1")
        .bind(f.root)
        .bind(f.foreign)
        .execute(moving.as_mut())
        .await
        .unwrap();
    let url = format!("/api/v1/tasks/{}", f.child);
    let edit = f.request(
        Method::PATCH,
        &url,
        Some(json!({"depends_on_task_ids":[f.root]})),
    );
    let result = tokio::time::timeout(std::time::Duration::from_secs(3), edit)
        .await
        .unwrap();
    assert!(
        matches!(result.status, StatusCode::CONFLICT | StatusCode::NOT_FOUND),
        "{}",
        result.text
    );
    moving.commit().await.unwrap();
    let saved: i64 = sqlx::query_scalar("SELECT count(*) FROM task_dependencies WHERE task_id=$1")
        .bind(f.child)
        .fetch_one(pool)
        .await
        .unwrap();
    assert_eq!(saved, 0);
}

#[tokio::test]
async fn task_queue_rechecks_the_team_after_waiting_for_the_task_lock() {
    let Some(db) = migrated_test_db_or_skip("team-queue-move").await else {
        return;
    };
    let f = Fixture::new(&db).await;
    let pool = &f.app.pool;
    let mut moving = pool.begin().await.unwrap();
    sqlx::query("UPDATE tasks SET team_id=$2 WHERE id=$1")
        .bind(f.child)
        .bind(f.foreign)
        .execute(moving.as_mut())
        .await
        .unwrap();
    let url = format!("/api/v1/tasks/{}/queue", f.child);
    let (result, ()) = tokio::join!(f.request(Method::POST, &url, Some(json!({}))), async {
        support::db::wait_for_lock_wait(
            pool,
            "FROM tasks WHERE id = $1",
            Some(false),
            "queue task",
        )
        .await;
        moving.commit().await.unwrap();
    });
    assert_eq!(result.status, StatusCode::NOT_FOUND);
    let saved: (String, i64) = sqlx::query_as(
        "SELECT status,(SELECT count(*) FROM worker_commands WHERE task_id=$1)
           FROM tasks WHERE id=$1",
    )
    .bind(f.child)
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!(saved, ("backlog".into(), 0));
}

#[tokio::test]
async fn task_cancel_rechecks_run_assignments_and_protects_hidden_parent_goals() {
    let Some(db) = migrated_test_db_or_skip("team-cancel-assignment").await else {
        return;
    };
    let f = Fixture::new(&db).await;
    let pool = &f.app.pool;
    let run = Uuid::now_v7();
    sqlx::query("UPDATE tasks SET status='review' WHERE id=$1")
        .bind(f.child)
        .execute(pool)
        .await
        .unwrap();
    sqlx::query(
        "INSERT INTO runs (id,task_id,attempt_number,status,agent_team_id,reviewer_team_id)
                 VALUES ($1,$2,1,'waiting_for_approval',$3,$3)",
    )
    .bind(run)
    .bind(f.child)
    .bind(f.local)
    .execute(pool)
    .await
    .unwrap();
    let mut moving = pool.begin().await.unwrap();
    sqlx::query("UPDATE runs SET reviewer_team_id=$2 WHERE id=$1")
        .bind(run)
        .bind(f.foreign)
        .execute(moving.as_mut())
        .await
        .unwrap();
    let url = format!("/api/v1/tasks/{}/cancel", f.child);
    let (result, ()) = tokio::join!(f.request(Method::POST, &url, Some(json!({}))), async {
        support::db::wait_for_lock_wait(
            pool,
            "FROM runs WHERE task_id",
            Some(false),
            "active run lock",
        )
        .await;
        moving.commit().await.unwrap();
    });
    assert_eq!(result.status, StatusCode::NOT_FOUND);
    f.denied(
        Method::POST,
        &format!("/api/v1/tasks/{}/cancel", f.linked),
        Some(json!({})),
    )
    .await;
    let saved: (String, String, String) = sqlx::query_as(
        "SELECT t.status,r.status,(SELECT status FROM tasks WHERE id=$2)
         FROM tasks t JOIN runs r ON r.task_id=t.id WHERE r.id=$1",
    )
    .bind(run)
    .bind(f.linked)
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!(
        saved,
        (
            "review".into(),
            "waiting_for_approval".into(),
            "backlog".into()
        )
    );
}

#[tokio::test]
async fn task_cancellation_cannot_cancel_an_inaccessible_active_run() {
    let Some(db) = migrated_test_db_or_skip("team-cancel").await else {
        return;
    };
    let f = Fixture::new(&db).await;
    let pool = &f.app.pool;
    let run = Uuid::now_v7();
    let task_path = format!("/api/v1/tasks/{}", f.child);
    let queued = f
        .request(Method::POST, &format!("{task_path}/queue"), Some(json!({})))
        .await;
    assert_eq!(queued.status, 200, "{}", queued.text);
    sqlx::query("UPDATE tasks SET status='running' WHERE id=$1")
        .bind(f.child)
        .execute(pool)
        .await
        .unwrap();
    sqlx::query(
        "INSERT INTO runs (id,task_id,attempt_number,status,agent_team_id,reviewer_team_id)
        VALUES ($1,$2,1,'running',$3,$4)",
    )
    .bind(run)
    .bind(f.child)
    .bind(f.local)
    .bind(f.foreign)
    .execute(pool)
    .await
    .unwrap();
    let cancel = || async {
        f.request(
            Method::POST,
            &format!("{task_path}/cancel"),
            Some(json!({})),
        )
        .await
    };
    let persisted = || async {
        sqlx::query_as::<_, (String, String, String)>(
            "SELECT t.status,r.status,c.status FROM tasks t
          JOIN runs r ON r.task_id=t.id JOIN worker_commands c ON c.task_id=t.id WHERE r.id=$1",
        )
        .bind(run)
        .fetch_one(pool)
        .await
        .unwrap()
    };
    let before = persisted().await;
    assert_eq!(cancel().await.status, 404);
    assert_eq!(persisted().await, before);
    sqlx::query(
        "INSERT INTO personal_access_token_teams(token_id,team_id,created_at) VALUES($1,$2,now())",
    )
    .bind(f.token_id)
    .bind(f.foreign)
    .execute(pool)
    .await
    .unwrap();
    assert_eq!(cancel().await.status, 200);
    assert_eq!(
        persisted().await,
        ("cancelled".into(), "cancelled".into(), "cancelled".into())
    );
}

#[tokio::test]
async fn team_directory_and_agent_activity_do_not_disclose_a_different_team() {
    let Some(db) = migrated_test_db_or_skip("team-roster").await else {
        return;
    };
    let f = Fixture::new(&db).await;
    let path = format!("/api/v1/projects/{}", f.project);
    let agent = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO agent_instances (id,project_id,team_id,role_key,name,status)
         VALUES ($1,$2,$3,'qa','Visible QA','active')",
    )
    .bind(agent)
    .bind(f.project)
    .bind(f.local)
    .execute(&f.app.pool)
    .await
    .unwrap();
    sqlx::query("INSERT INTO runs (id,task_id,agent_id,attempt_number,status,agent_team_id,reviewer_team_id,dispatched_model)
        VALUES ($1,$2,$3,1,'running',$4,$5,'example/other-team')")
        .bind(Uuid::now_v7()).bind(f.child).bind(agent).bind(f.local).bind(f.foreign)
        .execute(&f.app.pool).await.unwrap();
    let agents = f.get(&format!("{path}/agents?limit=1")).await;
    assert_eq!(agents["has_more"], false);
    assert_eq!(agents["items"][0]["name"], "Visible QA");
    assert!(agents["items"][0]["active_run_id"].is_null());
    assert!(agents["items"][0]["active_model"].is_null());
    let teams = f.get(&format!("{path}/teams")).await;
    assert_eq!(teams["items"].as_array().unwrap().len(), 1);
    assert_eq!(teams["items"][0]["id"], f.local.to_string());
    f.get(&format!("{path}/roles")).await;
    f.get(&format!("{path}/teams/{}", f.local)).await;
    for suffix in [
        format!("teams/{}", f.foreign),
        format!("agents?team_id={}", f.foreign),
        format!("roles?team_id={}", f.foreign),
    ] {
        f.denied(Method::GET, &format!("{path}/{suffix}"), None)
            .await;
    }
}

#[tokio::test]
async fn team_writes_cannot_cross_the_grant_or_change_project_wide_state() {
    let Some(db) = migrated_test_db_or_skip("team-mutations").await else {
        return;
    };
    let f = Fixture::new(&db).await;
    let path = format!("/api/v1/projects/{}", f.project);
    let tasks = format!("{path}/tasks");
    let created = f
        .request(
            Method::POST,
            &tasks,
            Some(json!({"title":"Allowed proposal","team_id":f.local})),
        )
        .await;
    assert_eq!(created.status, 200, "{}", created.text);
    let id = created.body["id"].as_str().unwrap();
    let task = format!("/api/v1/tasks/{id}");
    for patch in [
        json!({"team_id":f.foreign}),
        json!({"parent_id":f.hidden}),
        json!({"depends_on_task_ids":[f.hidden]}),
    ] {
        f.denied(Method::PATCH, &task, Some(patch)).await;
    }
    for body in [
        json!({"title":"No team"}),
        json!({"title":"Foreign","team_id":f.foreign}),
        json!({"title":"Wrong parent","team_id":f.local,"parent_id":f.hidden}),
        json!({"title":"Wrong edge","team_id":f.local,"depends_on_task_ids":[f.hidden_child]}),
    ] {
        f.denied(Method::POST, &tasks, Some(body)).await;
    }
    f.denied(
        Method::DELETE,
        &format!("/api/v1/tasks/{}", f.hidden_child),
        None,
    )
    .await;
    f.denied(Method::POST, &format!("{path}/loop/pause"), Some(json!({})))
        .await;
    f.denied(
        Method::PATCH,
        &path,
        Some(json!({"default_branch":"staging"})),
    )
    .await;
    f.hidden_tool(
        "atrium_task_create",
        json!({"project_id":f.project,"title":"Missing team"}),
    )
    .await;
    let result = f
        .request(Method::PATCH, &task, Some(json!({"title":"Scoped edit"})))
        .await;
    assert_eq!(result.status, 200, "{}", result.text);
    let saved:(i64,i64,String)=sqlx::query_as(
        "SELECT count(*), count(*) FILTER(WHERE title='Scoped edit' AND team_id=$2 AND parent_id IS NULL),
         (SELECT default_branch FROM projects WHERE id=$1) FROM tasks WHERE project_id=$1 AND deleted_at IS NULL")
        .bind(f.project).bind(f.local).fetch_one(&f.app.pool).await.unwrap();
    assert_eq!(saved, (6, 1, "dev".to_owned()));
}

#[tokio::test]
async fn team_knowledge_preserves_active_shared_guidelines_and_only_local_proposals() {
    let Some(db) = migrated_test_db_or_skip("team-knowledge").await else {
        return;
    };
    let f = Fixture::new(&db).await;
    let project = f.project;
    let path = format!("/api/v1/projects/{project}/knowledge");
    let session = login(&f.app, "team-scope@example.test").await;
    let mut docs = Vec::new();
    for (team, name, key) in [
        (Some(f.local), "Visible guidance", "visible-guidance"),
        (None, "Shared guidance", "shared-guidance"),
        (Some(f.foreign), "Other team guidance", "foreign-guidance"),
    ] {
        let body = json!({"title":name,"body":name,"scope":"role","role_key":"reviewer","stable_key":key,"team_id":team});
        let proposed = send_json(
            &f.app,
            Method::POST,
            &format!("{path}/proposals"),
            session.mutation_headers(),
            Some(&body),
        )
        .await;
        assert_eq!(proposed.status, 200, "{}", proposed.text);
        let id = proposed.body["id"].as_str().unwrap();
        let approval = send_json(
            &f.app,
            Method::POST,
            &format!("{path}/{id}/approve"),
            session.mutation_headers(),
            Some(&json!({})),
        )
        .await;
        assert_eq!(approval.status, 200, "{}", approval.text);
        docs.push(id.to_owned());
    }
    let hidden = &docs[2];
    for endpoint in ["?q=guidance&limit=2", "/search?q=guidance&limit=2"] {
        let page = f.get(&format!("{path}{endpoint}")).await;
        assert_eq!(page["items"].as_array().unwrap().len(), 2);
        assert_eq!(page["has_more"], false);
    }
    for endpoint in ["", "/history"] {
        f.get(&format!("{path}/{}{endpoint}", docs[0])).await;
        f.denied(Method::GET, &format!("{path}/{hidden}{endpoint}"), None)
            .await;
    }
    let active = f
        .get(&format!(
            "{path}/active?role_key=reviewer&team_id={}",
            f.local
        ))
        .await;
    for id in &docs[..2] {
        assert!(active.to_string().contains(id));
    }
    for (tool, args) in [
        ("atrium_knowledge_list", json!({"project_id":project})),
        (
            "atrium_knowledge_search",
            json!({"project_id":project,"query":"guidance","limit":2}),
        ),
    ] {
        let page = f.data(tool, args).await;
        assert!(page.to_string().contains(&docs[0]));
        assert!(page.to_string().contains(&docs[1]));
        assert!(!page.to_string().contains(hidden));
    }
    f.hidden_tool(
        "atrium_knowledge_get",
        json!({"project_id":project,"document_id":hidden}),
    )
    .await;
    let proposal = json!({"title":"Pending team note","body":"Review this note","scope":"role","role_key":"reviewer","stable_key":"pending-note"});
    f.denied(Method::POST, &path, Some(proposal.clone())).await;
    let mut proposal = proposal;
    proposal["team_id"] = json!(f.foreign);
    f.denied(Method::POST, &path, Some(proposal.clone())).await;
    proposal["team_id"] = json!(f.local);
    let saved = f.request(Method::POST, &path, Some(proposal)).await;
    assert_eq!(saved.status, 200, "{}", saved.text);
    assert_eq!(saved.body["status"], "proposed");
    let records: Vec<Uuid> = sqlx::query_scalar(
        "SELECT team_id FROM knowledge_documents WHERE project_id=$1 AND stable_key='pending-note'",
    )
    .bind(project)
    .fetch_all(&f.app.pool)
    .await
    .unwrap();
    assert_eq!(records, vec![f.local]);
}

#[tokio::test]
async fn scoped_mcp_knowledge_revalidates_current_team_on_replay() {
    let Some(db) = migrated_test_db_or_skip("team-doc-replay").await else {
        return;
    };
    let f = Fixture::new(&db).await;
    let tool = "atrium_knowledge_propose";
    let mut input = json!({"project_id":f.project,"scope":"project","title":"Scoped note","body":"Review this proposed note.",
        "idempotency_key":"knowledge-team-example"});
    f.hidden_tool(tool, input.clone()).await;
    input["team_id"] = json!(f.foreign);
    f.hidden_tool(tool, input.clone()).await;
    input["team_id"] = json!(f.local);
    let note = f.data(tool, input.clone()).await;
    assert_eq!(note["status"], "proposed");
    let id = Uuid::parse_str(note["id"].as_str().unwrap()).unwrap();
    assert_eq!(f.data(tool, input.clone()).await, note);
    // Document identity (including its team) is immutable. Change the grant.
    sqlx::query("UPDATE personal_access_token_teams SET team_id=$2 WHERE token_id=$1")
        .bind(f.token_id)
        .bind(f.foreign)
        .execute(&f.app.pool)
        .await
        .unwrap();
    f.hidden_tool(tool, input).await;
    let docs:Vec<(Uuid,Uuid,String)>=sqlx::query_as(
        "SELECT id,team_id,status FROM knowledge_documents WHERE project_id=$1 AND title='Scoped note'")
        .bind(f.project).fetch_all(&f.app.pool).await.unwrap();
    assert_eq!(docs, vec![(id, f.local, "proposed".to_string())]);
}

#[tokio::test]
async fn scoped_mcp_proposal_checks_team_and_replay_after_reassignment() {
    let Some(db) = migrated_test_db_or_skip("team-proposal").await else {
        return;
    };
    let f = Fixture::new(&db).await;
    let proposal = json!({"project_id":f.project,"team_id":f.local,"title":"Scoped proposal","parent_id":f.root,
        "depends_on_task_ids":[f.child],"idempotency_key":"team-proposal-local"});
    let task = f.data("atrium_task_create", proposal.clone()).await;
    assert_eq!(task["status"], "backlog");
    assert_eq!(task["team_id"], f.local.to_string());
    let id = Uuid::parse_str(task["id"].as_str().unwrap()).unwrap();
    assert_eq!(
        f.data("atrium_task_create", proposal.clone()).await["id"],
        task["id"]
    );
    for (key, value) in [
        ("team_id", json!(f.foreign)),
        ("parent_id", json!(f.hidden)),
        ("depends_on_task_ids", json!([f.hidden_child])),
    ] {
        let mut bad = proposal.clone();
        bad[key] = value;
        bad["idempotency_key"] = json!("team-proposal-new");
        f.hidden_tool("atrium_task_create", bad).await;
    }
    sqlx::query("UPDATE tasks SET team_id=$2 WHERE id=$1")
        .bind(id)
        .bind(f.foreign)
        .execute(&f.app.pool)
        .await
        .unwrap();
    f.hidden_tool("atrium_task_create", proposal).await;
    let saved: Vec<Uuid> =
        sqlx::query_scalar("SELECT id FROM tasks WHERE project_id=$1 AND title='Scoped proposal'")
            .bind(f.project)
            .fetch_all(&f.app.pool)
            .await
            .unwrap();
    assert_eq!(saved, vec![id]);
}

#[tokio::test]
async fn narrower_credential_cannot_remove_hidden_edges_or_use_project_wide_routes() {
    let Some(db) = migrated_test_db_or_skip("team-links-edit").await else {
        return;
    };
    let f = Fixture::new(&db).await;
    let url = format!("/api/v1/tasks/{}", f.linked);
    // The operator sees only one of two prerequisites. Submitting the visible
    // set must never silently unblock the task by erasing the other dependency.
    for patch in [
        json!({"depends_on_task_ids":[f.child]}),
        json!({"parent_id":null}),
    ] {
        f.denied(Method::PATCH, &url, Some(patch)).await;
    }
    let edited = f
        .request(
            Method::PATCH,
            &url,
            Some(json!({"title":"Updated local title"})),
        )
        .await;
    assert_eq!(edited.status, 200, "{}", edited.text);
    f.assert_visible(&edited.text);
    let primary = format!("/api/v1/projects/{}", f.project);
    for suffix in [
        "loop",
        "memberships",
        "briefs",
        "audit-reports",
        "needs-attention",
    ] {
        f.denied(Method::GET, &format!("{primary}/{suffix}"), None)
            .await;
    }
    for suffix in ["loop/start", "teams", "roles", "agents"] {
        f.denied(
            Method::POST,
            &format!("{primary}/{suffix}"),
            Some(json!({})),
        )
        .await;
    }
    f.denied(Method::DELETE, &url, None).await;
    let session = login(&f.app, "team-scope@example.test").await;
    let linked = send_json(
        &f.app,
        Method::PATCH,
        &format!("/api/v1/tasks/{}", f.hidden_child),
        session.mutation_headers(),
        Some(&json!({"depends_on_task_ids":[f.child]})),
    )
    .await;
    assert_eq!(linked.status, 200, "{}", linked.text);
    f.denied(Method::DELETE, &format!("/api/v1/tasks/{}", f.child), None)
        .await;
    let saved:(Uuid,i64)=sqlx::query_as(
        "SELECT parent_id,(SELECT count(*) FROM task_dependencies WHERE task_id=$1) FROM tasks WHERE id=$1 AND deleted_at IS NULL")
        .bind(f.linked).fetch_one(&f.app.pool).await.unwrap();
    assert_eq!(saved, (f.hidden, 2));
}
