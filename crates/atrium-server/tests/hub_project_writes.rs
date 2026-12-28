//! Project settings and destructive lifecycle actions over the public API.
//! Hold a real SQL write, change another input and check the committed result.

mod p7_03_support;
mod support;

use axum::http::{HeaderMap, Method, StatusCode, header};
use p7_03_support::{
    TestApp, TestResponse, add_membership, bearer_headers, create_pat, dt, login, seed_account,
    seed_project, send_json,
};
use serde_json::{Value, json};
use support::db::{
    TestDatabase, during_write, migrated_test_db_or_skip, wait_for_lock_wait, with_one_connection,
};
use uuid::Uuid;

struct Projects {
    app: TestApp,
    actor: Uuid,
    headers: HeaderMap,
    target: Uuid,
    other: Uuid,
}

impl Projects {
    async fn new(db: &TestDatabase) -> Self {
        let app = TestApp::new(db, dt("2026-12-16T12:00:00.000Z"));
        let pool = &app.pool;
        let actor = seed_account(pool, "lead@example.test", "member").await;
        let target = seed_project(pool, "alpha", "Alpha", actor).await;
        let other = seed_project(pool, "bravo", "Bravo", actor).await;
        add_membership(pool, target, actor, "manager", actor).await;
        add_membership(pool, other, actor, "manager", actor).await;
        let headers = login(&app, "lead@example.test").await.mutation_headers();
        Self {
            app,
            actor,
            headers,
            target,
            other,
        }
    }

    fn path(&self, suffix: &str) -> String {
        format!("/api/v1/projects/{}{suffix}", self.target)
    }

    async fn submit(
        &self,
        method: Method,
        suffix: &str,
        rev: u64,
        body: Option<Value>,
    ) -> TestResponse {
        let mut headers = self.headers.clone();
        headers.insert(header::IF_MATCH, format!("W/\"{rev}\"").parse().unwrap());
        send_json(
            &self.app,
            method,
            &self.path(suffix),
            headers,
            body.as_ref(),
        )
        .await
    }

    async fn archive_other(&self) {
        sqlx::query(
            "UPDATE projects SET status='archived',archived_at=now() WHERE id=$1 RETURNING id",
        )
        .bind(self.other)
        .fetch_one(&self.app.pool)
        .await
        .unwrap();
    }

    async fn replace(&self, headers: HeaderMap) -> TestResponse {
        send_json(&self.app,Method::POST,&self.path("/permanent-delete"),headers,
            Some(&json!({"confirmation":"Alpha","expected_revision":1,"replacement_project_id":self.other}))).await
    }

    async fn intact(&self) {
        let kept:bool=sqlx::query_scalar("SELECT
            EXISTS(SELECT FROM projects WHERE id=$1 AND status='active' AND deleted_at IS NULL
                   AND permanently_deleted_at IS NULL AND name='Alpha')
            AND EXISTS(SELECT FROM projects WHERE id=$2 AND status='archived' AND archived_at IS NOT NULL)
            AND EXISTS(SELECT FROM project_memberships WHERE project_id=$1 AND account_id=$3 AND role='manager')
            AND NOT EXISTS(SELECT FROM delete_receipts)
            AND NOT EXISTS(SELECT FROM delete_cleanup_jobs)
            AND NOT EXISTS(SELECT FROM events WHERE type='project.permanently_deleted')
            AND NOT EXISTS(SELECT FROM audit_events WHERE action='project.permanently_deleted')")
            .bind(self.target).bind(self.other).bind(self.actor).fetch_one(&self.app.pool).await.unwrap();
        assert!(kept);
    }
}

#[tokio::test]
async fn project_pat_profile_exposes_only_current_roles_with_project_read() {
    let Some(db) = migrated_test_db_or_skip("hub_pat_profile_roles").await else {
        return;
    };
    let p = Projects::new(&db).await;
    let (read, _) = create_pat(
        &p.app.pool,
        p.actor,
        &[p.target],
        &["project:read"],
        true,
        "profile",
    )
    .await;
    let (other, _) = create_pat(
        &p.app.pool,
        p.actor,
        &[p.target],
        &["task:read"],
        true,
        "tasks",
    )
    .await;
    for route in ["/api/v1/auth/session", "/api/v1/auth/me"] {
        let scoped = send_json(&p.app, Method::GET, route, bearer_headers(&read), None).await;
        assert_eq!(scoped.status, StatusCode::OK);
        let projects = scoped.body["available_projects"].as_array().unwrap();
        assert_eq!(projects.len(), 1);
        assert_eq!(projects[0]["id"], json!(p.target));
        assert_eq!(projects[0]["role"], "manager");
        assert!(!scoped.text.contains("Bravo"));
        assert!(scoped.body["csrf_token"].is_null());
        let tasks = send_json(&p.app, Method::GET, route, bearer_headers(&other), None).await;
        assert_eq!(tasks.status, StatusCode::OK);
        assert_eq!(tasks.body["available_projects"], json!([]));
    }
    sqlx::query("DELETE FROM project_memberships WHERE account_id=$1 AND project_id=$2")
        .bind(p.actor)
        .bind(p.target)
        .execute(&p.app.pool)
        .await
        .unwrap();
    let lost = send_json(
        &p.app,
        Method::GET,
        "/api/v1/auth/session",
        bearer_headers(&read),
        None,
    )
    .await;
    assert_eq!(lost.status, StatusCode::OK);
    assert_eq!(lost.body["available_projects"], json!([]));
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn project_and_membership_changes_publish_only_committed_refresh_events() {
    let Some(db) = migrated_test_db_or_skip("hub_project_events").await else {
        return;
    };
    let p = Projects::new(&db).await;
    let member = seed_account(&p.app.pool, "new@example.test", "member").await;
    let created = send_json(
        &p.app,
        Method::POST,
        "/api/v1/projects",
        p.headers.clone(),
        Some(&json!({"name":"New workspace","description":"Private details"})),
    )
    .await;
    assert_eq!(created.status, StatusCode::OK, "{}", created.text);
    let id: Uuid = serde_json::from_value(created.body["id"].clone()).unwrap();
    let members = format!("/api/v1/projects/{id}/memberships");
    let target = format!("{members}/{member}");
    for (method, path, body, status) in [
        (
            Method::POST,
            &members,
            Some(json!({"role":"member","account_id":member})),
            StatusCode::OK,
        ),
        (
            Method::PATCH,
            &target,
            Some(json!({"role":"viewer"})),
            StatusCode::OK,
        ),
        (Method::DELETE, &target, None, StatusCode::NO_CONTENT),
    ] {
        let response = send_json(&p.app, method, path, p.headers.clone(), body.as_ref()).await;
        assert_eq!(response.status, status, "{}", response.text);
    }
    let rows: Vec<(String, Option<i64>, Value)> = sqlx::query_as(
        "SELECT type,resource_revision,payload FROM events WHERE project_id=$1
           AND (type LIKE 'membership.%' OR type LIKE 'project.%') ORDER BY seq",
    )
    .bind(id)
    .fetch_all(&p.app.pool)
    .await
    .unwrap();
    assert_eq!(
        rows.iter()
            .map(|(kind, _, _)| kind.as_str())
            .collect::<Vec<_>>(),
        [
            "project.created",
            "membership.added",
            "membership.updated",
            "membership.removed"
        ]
    );
    assert_eq!(rows[0].1, Some(1));
    assert_eq!(rows[0].2["status"], "active");
    assert!(!rows[0].2.to_string().contains("Private details"));
    for (record, role) in rows[1..].iter().zip(["member", "viewer", "viewer"]) {
        assert_eq!(record.2["account_id"], json!(member));
        assert_eq!(record.2["role"], role);
        assert!(!record.2.to_string().contains("new@example.test"));
    }
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn membership_writes_require_the_original_manager_and_session_after_audit() {
    for method in [Method::POST, Method::PATCH, Method::DELETE] {
        let Some(db) = migrated_test_db_or_skip("hub_membership_recheck").await else {
            return;
        };
        let p = Projects::new(&db).await;
        let pool = &p.app.pool;
        let member = seed_account(pool, "member@example.test", "member").await;
        let adding = method == Method::POST;
        if !adding {
            add_membership(pool, p.target, member, "viewer", p.actor).await;
        }
        let (path, body) = if adding {
            (
                p.path("/memberships"),
                Some(json!({"account_id":member,"role":"manager"})),
            )
        } else {
            (
                p.path(&format!("/memberships/{member}")),
                (method == Method::PATCH).then(|| json!({"role":"manager"})),
            )
        };
        let result=during_write(pool,"audit_events",
            send_json(&p.app,method,&path,p.headers.clone(),body.as_ref()),async{
                if adding {
                    sqlx::query("UPDATE project_memberships SET role='viewer' WHERE project_id=$1 AND account_id=$2 RETURNING role")
                        .bind(p.target).bind(p.actor).fetch_one(pool).await.unwrap();
                }else {
                    sqlx::query("UPDATE sessions SET revoked_at=now() WHERE account_id=$1 RETURNING id")
                        .bind(p.actor).fetch_one(pool).await.unwrap();
                }
            }).await;
        if adding {
            result.assert_error(StatusCode::FORBIDDEN, "forbidden");
        } else {
            result.assert_error(StatusCode::UNAUTHORIZED, "session_expired");
        }
        let intact: bool = sqlx::query_scalar(
            "SELECT
            NOT EXISTS(SELECT FROM events WHERE type LIKE 'membership.%')
            AND NOT EXISTS(SELECT FROM audit_events WHERE action LIKE 'membership.%')
            AND (SELECT role FROM project_memberships WHERE project_id=$1 AND account_id=$2)
                IS NOT DISTINCT FROM $3::text",
        )
        .bind(p.target)
        .bind(member)
        .bind((!adding).then_some("viewer"))
        .fetch_one(pool)
        .await
        .unwrap();
        assert!(intact);
        db.cleanup().await.unwrap();
    }
}

#[tokio::test]
async fn project_creation_cannot_commit_a_roster_after_session_revocation() {
    let Some(db) = migrated_test_db_or_skip("hub_project_create_auth").await else {
        return;
    };
    let p = Projects::new(&db).await;
    let response = during_write(
        &p.app.pool,
        "audit_events",
        send_json(
            &p.app,
            Method::POST,
            "/api/v1/projects",
            p.headers.clone(),
            Some(&json!({"name":"Unconfirmed"})),
        ),
        async {
            sqlx::query("UPDATE sessions SET revoked_at=now() WHERE account_id=$1 RETURNING id")
                .bind(p.actor)
                .fetch_one(&p.app.pool)
                .await
                .unwrap();
        },
    )
    .await;
    response.assert_error(StatusCode::UNAUTHORIZED, "session_expired");
    let counts:(i64,i64,i64)=sqlx::query_as("SELECT (SELECT count(*) FROM projects),
        (SELECT count(*) FROM project_memberships),(SELECT count(*) FROM audit_events WHERE action='project.created')")
        .fetch_one(&p.app.pool).await.unwrap();
    assert_eq!(counts, (2, 2, 0));
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn project_delete_cannot_erase_a_late_demotion_of_its_own_manager() {
    let Some(db) = migrated_test_db_or_skip("hub_project_target_role_change").await else {
        return;
    };
    let p = Projects::new(&db).await;
    p.archive_other().await;
    let response=during_write(&p.app.pool,"budget_limits",p.replace(p.headers.clone()),async{
        sqlx::query("UPDATE project_memberships SET role='viewer' WHERE project_id=$1 AND account_id=$2 RETURNING role")
            .bind(p.target).bind(p.actor).fetch_one(&p.app.pool).await.unwrap();
    }).await;
    response.assert_error(StatusCode::FORBIDDEN, "forbidden");
    let intact:bool=sqlx::query_scalar("SELECT EXISTS(SELECT FROM project_memberships
        WHERE project_id=$1 AND account_id=$2 AND role='viewer') AND NOT EXISTS(SELECT FROM projects WHERE deleted_at IS NOT NULL)
        AND NOT EXISTS(SELECT FROM delete_receipts) AND (SELECT status='archived' FROM projects WHERE id=$3)")
        .bind(p.target).bind(p.actor).bind(p.other).fetch_one(&p.app.pool).await.unwrap();
    assert!(intact);
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn a_pending_design_generation_prevents_both_project_deletes_even_before_command_creation() {
    let Some(db) = migrated_test_db_or_skip("hub_project_pending_preview").await else {
        return;
    };
    let p = Projects::new(&db).await;
    let pool = &p.app.pool;
    let study = Uuid::now_v7();
    let round = Uuid::now_v7();
    let job = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO design_studies(id,project_id,title,created_by) VALUES($1,$2,'Waiting',$3)",
    )
    .bind(study)
    .bind(p.target)
    .bind(p.actor)
    .execute(pool)
    .await
    .unwrap();
    sqlx::query("INSERT INTO design_rounds(id,study_id,round_number) VALUES($1,$2,1)")
        .bind(round)
        .bind(study)
        .execute(pool)
        .await
        .unwrap();
    sqlx::query("INSERT INTO design_generation_jobs(id,project_id,study_id,round_id,idempotency_key,plan_hash,request_id,study_revision,payload,variant_count,source_ref,created_by)
        VALUES($1,$2,$3,$4,'preview',repeat('0',64),$5,1,'{}',2,'dev',$6)")
        .bind(job).bind(p.target).bind(study).bind(round).bind(Uuid::now_v7()).bind(p.actor).execute(pool).await.unwrap();
    let soft = send_json(&p.app, Method::DELETE, &p.path(""), p.headers.clone(), None).await;
    let permanent = send_json(
        &p.app,
        Method::POST,
        &p.path("/permanent-delete"),
        p.headers.clone(),
        Some(&json!({"confirmation":"Alpha"})),
    )
    .await;
    assert_eq!(
        (soft.status, permanent.status),
        (StatusCode::CONFLICT, StatusCode::CONFLICT)
    );
    assert_eq!(
        permanent.body["error"]["details"]["source"],
        "design_generation"
    );
    assert_eq!(permanent.body["error"]["details"]["job_id"], json!(job));
    let intact: bool = sqlx::query_scalar(
        "SELECT NOT EXISTS(SELECT FROM delete_receipts) AND
        EXISTS(SELECT FROM projects WHERE id=$1 AND deleted_at IS NULL)",
    )
    .bind(p.target)
    .fetch_one(pool)
    .await
    .unwrap();
    assert!(intact);
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn project_replacement_requires_management_of_both_projects() {
    let Some(db) = migrated_test_db_or_skip("hub_project_replacement_role").await else {
        return;
    };
    let p = Projects::new(&db).await;
    p.archive_other().await;
    sqlx::query(
        "UPDATE project_memberships SET role='viewer' WHERE project_id=$1 RETURNING account_id",
    )
    .bind(p.other)
    .fetch_one(&p.app.pool)
    .await
    .unwrap();
    let response = p.replace(p.headers.clone()).await;
    response.assert_error(StatusCode::FORBIDDEN, "forbidden");
    p.intact().await;
    sqlx::query("DELETE FROM project_memberships WHERE project_id=$1 RETURNING account_id")
        .bind(p.other)
        .fetch_one(&p.app.pool)
        .await
        .unwrap();
    let hidden = p.replace(p.headers.clone()).await;
    hidden.assert_error(StatusCode::CONFLICT, "conflict");
    assert_eq!(
        hidden.body["error"]["details"]["reason"],
        "replacement_invalid"
    );
    p.intact().await;
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn last_active_deletion_is_bound_to_the_selected_replacement_revision_even_on_replay() {
    let Some(db) = migrated_test_db_or_skip("hub_project_replacement_revision").await else {
        return;
    };
    let p = Projects::new(&db).await;
    p.archive_other().await;
    let submit = async |revision: u64| {
        send_json(
            &p.app,
            Method::POST,
            &p.path("/permanent-delete"),
            p.headers.clone(),
            Some(&json!({
                "confirmation":"Alpha","expected_revision":1,
                "replacement_project_id":p.other,"expected_replacement_revision":revision
            })),
        )
        .await
    };
    submit(1)
        .await
        .assert_error(StatusCode::CONFLICT, "revision_conflict");
    p.intact().await;
    let deleted = submit(2).await;
    assert_eq!(deleted.status, StatusCode::OK, "{}", deleted.text);
    let activated: (String, i64) =
        sqlx::query_as("SELECT status,revision FROM projects WHERE id=$1")
            .bind(p.other)
            .fetch_one(&p.app.pool)
            .await
            .unwrap();
    assert_eq!(activated, ("active".to_owned(), 3));
    let replay = submit(2).await;
    assert_eq!(replay.status, StatusCode::OK, "{}", replay.text);
    assert_eq!(replay.body["receipt_id"], deleted.body["receipt_id"]);
    assert_eq!(replay.body["already_deleted"], true);
    submit(3)
        .await
        .assert_error(StatusCode::CONFLICT, "revision_conflict");
    assert_eq!(
        sqlx::query_scalar::<_, i64>("SELECT count(*) FROM delete_receipts")
            .fetch_one(&p.app.pool)
            .await
            .unwrap(),
        1
    );
    let restored: Vec<(i64, Value)> = sqlx::query_as(
        "SELECT resource_revision,payload FROM events WHERE project_id=$1 AND type='project.restored'",
    ).bind(p.other).fetch_all(&p.app.pool).await.unwrap();
    assert_eq!(restored.len(), 1);
    assert_eq!(restored[0].0, 3);
    assert_eq!(restored[0].1["status"], "active");
    assert!(!restored[0].1.to_string().contains(&p.target.to_string()));
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn project_replacement_respects_the_tokens_project_grants_and_cleans_only_the_target() {
    let Some(db) = migrated_test_db_or_skip("hub_project_replacement_pat").await else {
        return;
    };
    let p = Projects::new(&db).await;
    p.archive_other().await;
    let (narrow, _) = create_pat(
        &p.app.pool,
        p.actor,
        &[p.target],
        &["project:write"],
        false,
        "narrow",
    )
    .await;
    p.replace(bearer_headers(&narrow))
        .await
        .assert_error(StatusCode::NOT_FOUND, "not_found");
    p.intact().await;
    let (both, id) = create_pat(
        &p.app.pool,
        p.actor,
        &[p.target, p.other],
        &["project:write"],
        false,
        "both",
    )
    .await;
    let response = with_one_connection(&p.app.pool, p.replace(bearer_headers(&both))).await;
    assert_eq!(response.status, StatusCode::OK, "{}", response.text);
    let remaining: Vec<Uuid> = sqlx::query_scalar(
        "SELECT project_id FROM personal_access_token_projects WHERE token_id=$1",
    )
    .bind(id)
    .fetch_all(&p.app.pool)
    .await
    .unwrap();
    assert_eq!(remaining, vec![p.other]);
    p.replace(bearer_headers(&both))
        .await
        .assert_error(StatusCode::NOT_FOUND, "not_found");
    let replay = p.replace(p.headers.clone()).await;
    assert_eq!(replay.status, StatusCode::OK, "{}", replay.text);
    assert_eq!(replay.body["already_deleted"], true);
    assert_eq!(replay.body["receipt_id"], response.body["receipt_id"]);
    assert_eq!(replay.body["replacement_project_id"], json!(p.other));
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn permanent_delete_checks_the_original_session_after_audit() {
    let Some(db) = migrated_test_db_or_skip("hub_project_delete_session").await else {
        return;
    };
    let p = Projects::new(&db).await;
    p.archive_other().await;
    let response = during_write(
        &p.app.pool,
        "audit_events",
        p.replace(p.headers.clone()),
        async {
            sqlx::query("UPDATE sessions SET revoked_at=now() WHERE account_id=$1 RETURNING id")
                .bind(p.actor)
                .fetch_one(&p.app.pool)
                .await
                .unwrap();
        },
    )
    .await;
    response.assert_error(StatusCode::UNAUTHORIZED, "session_expired");
    p.intact().await;
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn permanent_delete_checks_the_original_token_after_audit() {
    let Some(db) = migrated_test_db_or_skip("hub_project_delete_token").await else {
        return;
    };
    let p = Projects::new(&db).await;
    p.archive_other().await;
    let (token, id) = create_pat(
        &p.app.pool,
        p.actor,
        &[p.target, p.other],
        &["project:write"],
        false,
        "revoked",
    )
    .await;
    let response = during_write(
        &p.app.pool,
        "audit_events",
        p.replace(bearer_headers(&token)),
        async {
            sqlx::query(
                "UPDATE personal_access_tokens SET revoked_at=now() WHERE id=$1 RETURNING id",
            )
            .bind(id)
            .fetch_one(&p.app.pool)
            .await
            .unwrap();
        },
    )
    .await;
    response.assert_error(StatusCode::UNAUTHORIZED, "invalid_token");
    p.intact().await;
    let grants: i64 =
        sqlx::query_scalar("SELECT count(*) FROM personal_access_token_projects WHERE token_id=$1")
            .bind(id)
            .fetch_one(&p.app.pool)
            .await
            .unwrap();
    assert_eq!(grants, 2);
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn permanent_delete_rolls_back_if_the_replacement_manager_is_demoted() {
    let Some(db) = migrated_test_db_or_skip("hub_project_replace_role_change").await else {
        return;
    };
    let p = Projects::new(&db).await;
    p.archive_other().await;
    let response=during_write(&p.app.pool,"audit_events",p.replace(p.headers.clone()),async{
        sqlx::query("UPDATE project_memberships SET role='member' WHERE project_id=$1 AND account_id=$2 RETURNING role")
            .bind(p.other).bind(p.actor).fetch_one(&p.app.pool).await.unwrap();
    }).await;
    response.assert_error(StatusCode::FORBIDDEN, "forbidden");
    p.intact().await;
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn concurrent_permanent_deletes_cannot_remove_the_last_two_active_projects() {
    let Some(db) = migrated_test_db_or_skip("hub_projects_last_active").await else {
        return;
    };
    let p = Projects::new(&db).await;
    let pool = &p.app.pool;
    let second = seed_account(pool, "second@example.test", "member").await;
    add_membership(pool, p.other, second, "manager", p.actor).await;
    let other_headers = login(&p.app, "second@example.test")
        .await
        .mutation_headers();
    let mut blocker = pool.begin().await.unwrap();
    sqlx::query("LOCK TABLE delete_receipts IN SHARE MODE")
        .execute(blocker.as_mut())
        .await
        .unwrap();
    let remove = async |id: Uuid, title: &str, headers: HeaderMap| {
        send_json(
            &p.app,
            Method::POST,
            &format!("/api/v1/projects/{id}/permanent-delete"),
            headers,
            Some(&json!({"confirmation":title})),
        )
        .await
    };
    let first = remove(p.target, "Alpha", p.headers.clone());
    tokio::pin!(first);
    tokio::select! {
        response=&mut first=>panic!("first deletion completed before writing a receipt: {}",response.text),
        ()=wait_for_lock_wait(pool,"INSERT INTO delete_receipts",Some(false),"first delete receipt")=>{}
    }
    let second = remove(p.other, "Bravo", other_headers);
    tokio::pin!(second);
    let early = tokio::select! {
        response=&mut second=>Some(response),
        ()=async{
            tokio::time::timeout(std::time::Duration::from_secs(10),async {
                loop {
                    if sqlx::query_scalar::<_,bool>("SELECT count(*)>=2 FROM pg_stat_activity
                        WHERE datname=current_database() AND state='active' AND wait_event_type='Lock'")
                        .fetch_one(pool).await.unwrap() {break;}
                    tokio::task::yield_now().await;
                }
            }).await.expect("second deletion did not overlap the first");
        }=>None
    };
    blocker.commit().await.unwrap();
    let (a, b) = tokio::join!(first, async {
        if let Some(response) = early {
            response
        } else {
            second.await
        }
    });
    assert_eq!(a.status, StatusCode::OK, "{}", a.text);
    b.assert_error(StatusCode::CONFLICT, "conflict");
    let active: Vec<Uuid> =
        sqlx::query_scalar("SELECT id FROM projects WHERE status='active' AND deleted_at IS NULL")
            .fetch_all(pool)
            .await
            .unwrap();
    assert_eq!(active, vec![p.other]);
    let receipts: i64 = sqlx::query_scalar("SELECT count(*) FROM delete_receipts")
        .fetch_one(pool)
        .await
        .unwrap();
    assert_eq!(receipts, 1);
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn edit_archive_restore_and_both_deletes_are_bound_to_the_displayed_revision() {
    let Some(db) = migrated_test_db_or_skip("hub_project_revision").await else {
        return;
    };
    let p = Projects::new(&db).await;
    let edit = p
        .submit(
            Method::PATCH,
            "",
            1,
            Some(json!({"description":"First edit","expected_revision":1})),
        )
        .await;
    assert_eq!(edit.status, StatusCode::OK, "{}", edit.text);
    assert_eq!(edit.body["revision"], 2);
    assert_eq!(edit.header("etag"), Some("W/\"2\""));
    for (method, suffix, body) in [
        (
            Method::PATCH,
            "",
            Some(json!({"description":"Lost update","expected_revision":2})),
        ),
        (Method::POST, "/archive", Some(json!({}))),
        (Method::DELETE, "", None),
        (
            Method::POST,
            "/permanent-delete",
            Some(json!({"confirmation":"Alpha"})),
        ),
    ] {
        let response = p.submit(method, suffix, 1, body).await;
        response.assert_error(StatusCode::CONFLICT, "revision_conflict");
        assert_eq!(response.body["error"]["details"]["revision"], 2);
    }
    let archived = p
        .submit(
            Method::POST,
            "/archive",
            2,
            Some(json!({"expected_revision":2})),
        )
        .await;
    assert_eq!(archived.status, StatusCode::OK, "{}", archived.text);
    assert_eq!(archived.body["revision"], 3);
    assert_eq!(archived.body["description"], "First edit");
    for (rev, body) in [(2, 3), (3, 2)] {
        p.submit(
            Method::POST,
            "/restore",
            rev,
            Some(json!({"expected_revision":body})),
        )
        .await
        .assert_error(StatusCode::CONFLICT, "revision_conflict");
    }
    let restored = p
        .submit(
            Method::POST,
            "/restore",
            3,
            Some(json!({"expected_revision":3})),
        )
        .await;
    assert_eq!(restored.status, StatusCode::OK, "{}", restored.text);
    assert_eq!(restored.header("etag"), Some("W/\"4\""));
    let get = send_json(&p.app, Method::GET, &p.path(""), p.headers.clone(), None).await;
    assert_eq!(get.body["revision"], 4);
    assert_eq!(get.header("etag"), Some("W/\"4\""));
    let list = send_json(
        &p.app,
        Method::GET,
        "/api/v1/projects",
        p.headers.clone(),
        None,
    )
    .await;
    let row = list.body["items"]
        .as_array()
        .unwrap()
        .iter()
        .find(|row| row["id"] == p.target.to_string())
        .unwrap();
    assert_eq!(row["revision"], get.body["revision"]);
    check_project_deletion_and_events(&p).await;
    db.cleanup().await.unwrap();
}

async fn check_project_deletion_and_events(p: &Projects) {
    assert_eq!(
        p.submit(Method::DELETE, "", 4, None).await.status,
        StatusCode::OK
    );
    let purged = p
        .submit(
            Method::POST,
            "/permanent-delete",
            4,
            Some(json!({"confirmation":"Alpha"})),
        )
        .await;
    purged.assert_error(StatusCode::CONFLICT, "revision_conflict");
    let mut receipt = Value::Null;
    for replay in [false, true] {
        let deleted = p
            .submit(
                Method::POST,
                "/permanent-delete",
                5,
                Some(json!({"confirmation":"Alpha","expected_revision":5})),
            )
            .await;
        assert_eq!(deleted.status, StatusCode::OK, "{}", deleted.text);
        assert_eq!(deleted.body["already_deleted"], replay);
        if replay {
            assert_eq!(deleted.body["receipt_id"], receipt);
        }
        receipt = deleted.body["receipt_id"].clone();
    }
    let commits: i64 =
        sqlx::query_scalar("SELECT count(*) FROM delete_receipts WHERE target_id=$1")
            .bind(p.target)
            .fetch_one(&p.app.pool)
            .await
            .unwrap();
    assert_eq!(commits, 1);
    let events: Vec<(String,Option<i64>,Value)> = sqlx::query_as(
        "SELECT type,resource_revision,payload FROM events WHERE project_id=$1 AND resource_kind='project'
           AND resource_id=$1::uuid::text ORDER BY seq",
    ).bind(p.target).fetch_all(&p.app.pool).await.unwrap();
    assert_eq!(
        events
            .iter()
            .map(|(kind, rev, _)| (kind.as_str(), *rev))
            .collect::<Vec<_>>(),
        [
            ("project.updated", Some(2)),
            ("project.archived", Some(3)),
            ("project.restored", Some(4)),
            ("project.deleted", Some(5)),
            ("project.permanently_deleted", Some(6)),
        ]
    );
    assert_eq!(events[0].2["changed_fields"], json!(["description"]));
    assert!(!events[0].2.to_string().contains("First edit"));
    assert_eq!(events[1].2["status"], "archived");
    assert_eq!(events[2].2["status"], "active");
}

#[tokio::test]
async fn project_settings_and_lifecycle_recheck_the_session_at_commit() {
    for (method, suffix, body) in [
        (Method::PATCH, "", Some(json!({"name":"Unapproved change"}))),
        (Method::POST, "/archive", Some(json!({}))),
        (Method::POST, "/restore", Some(json!({}))),
        (Method::DELETE, "", None),
    ] {
        let Some(db) = migrated_test_db_or_skip("hub_project_session").await else {
            return;
        };
        let p = Projects::new(&db).await;
        let id = if suffix == "/restore" {
            p.archive_other().await;
            p.other
        } else {
            p.target
        };
        let url = format!("/api/v1/projects/{id}{suffix}");
        let result = during_write(
            &p.app.pool,
            "audit_events",
            send_json(&p.app, method, &url, p.headers.clone(), body.as_ref()),
            async {
                sqlx::query(
                    "UPDATE sessions SET revoked_at=now() WHERE account_id=$1 RETURNING id",
                )
                .bind(p.actor)
                .fetch_one(&p.app.pool)
                .await
                .unwrap();
            },
        )
        .await;
        result.assert_error(StatusCode::UNAUTHORIZED, "session_expired");
        let intact: bool = sqlx::query_scalar(
            "SELECT name='Alpha' AND status='active' AND deleted_at IS NULL
            AND (SELECT status=$3 FROM projects WHERE id=$2)
            AND NOT EXISTS(SELECT FROM events WHERE type LIKE 'project.%')
            AND NOT EXISTS(SELECT FROM audit_events WHERE action IN
              ('project.updated','project.archived','project.restored','project.deleted'))
            FROM projects WHERE id=$1",
        )
        .bind(p.target)
        .bind(p.other)
        .bind(if suffix == "/restore" {
            "archived"
        } else {
            "active"
        })
        .fetch_one(&p.app.pool)
        .await
        .unwrap();
        assert!(intact);
        db.cleanup().await.unwrap();
    }
}
