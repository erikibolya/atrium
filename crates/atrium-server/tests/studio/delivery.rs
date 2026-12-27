//! Real worker + Git + HTTP + PostgreSQL for the Hub's manual delivery path.
//! Both destinations use the in-memory provider. Nothing can reach a forge.

use super::*;
use atrium_server::environments::EnvironmentProviderRegistry;

const CONTENT: &str = "pub fn answer() -> u32 { 42 }\n";

pub(super) fn isolate(app: &mut TestApp) {
    app.state = app
        .state
        .clone()
        .with_environment_providers(EnvironmentProviderRegistry::with_fake());
    app.router = atrium_server::build_router(app.state.clone());
}

pub(super) async fn prepare(
    app: &TestApp,
    project: Uuid,
    session: &p3_04_support::Session,
) -> Vec<FakeScript> {
    for (name, kind, policy, order) in [
        ("Test beta", "beta", "manual", 1),
        ("Test production", "production", "approval", 2),
    ] {
        let response = send_json(
            app,
            Method::POST,
            &format!("/api/v1/projects/{project}/environments"),
            session.mutation_headers(),
            Some(&json!({
                "name": name, "slug": kind, "kind": kind, "order": order,
                "deploy_policy": policy, "protected": kind == "production",
                "provider_config":{"provider":"fake","fake_outcome":"succeed"}
            })),
        )
        .await;
        assert_eq!(response.status, StatusCode::OK, "{}", response.text);
    }
    sqlx::query(
        "UPDATE projects SET review_policy='full_autonomy',
         verify_command='git grep --untracked -q answer -- src/lib.rs' WHERE id=$1",
    )
    .bind(project)
    .execute(&app.pool)
    .await
    .unwrap();
    seed_task(&app.pool, project, "Return the verified answer").await;
    vec![
        s02_agent_script("Added the answer function.")
            .with_usage(23, 7, 45)
            .with_file_edit("src/lib.rs", CONTENT),
        s02_reviewer_script(approve_json()).with_usage(11, 3, 5),
    ]
}

pub(super) async fn verify_merge(
    app: &TestApp,
    fixture: &WorkerFixture,
    project: Uuid,
    supervisor: &SupervisorService,
) {
    let (task, commit) = tokio::time::timeout(Duration::from_secs(90), async {
        let mut ticks = tokio::time::interval(Duration::from_millis(500));
        loop {
            ticks.tick().await;
            supervisor.tick(OffsetDateTime::now_utc()).await.unwrap();
            let row: Option<(Uuid, String)> = sqlx::query_as(
                "SELECT t.id,r.merge_commit FROM tasks t JOIN runs r ON r.task_id=t.id
                 JOIN review_decisions d ON d.run_id=r.id AND d.task_id=t.id
                 WHERE t.project_id=$1 AND t.status='blocked' AND r.status='succeeded'
                   AND r.verify_exit_code=0 AND r.merge_commit IS NOT NULL
                   AND d.source='reviewer_agent' AND d.verdict='approve'
                   AND d.policy_snapshot->'independent_review'='true'::jsonb
                   AND d.policy_snapshot->>'approved_head'=r.head_commit
                   AND d.policy_snapshot->>'approved_base'=r.base_commit",
            )
            .bind(project)
            .fetch_optional(&app.pool)
            .await
            .unwrap();
            if let Some(row) = row {
                break row;
            }
        }
    })
    .await
    .expect("Missing independently reviewed test merge");
    let repo = fixture.repo_root.join(project.to_string());
    let git = |args: &[&str]| {
        String::from_utf8(fixture_git_output(
            &repo,
            args,
            &fixture.root.join("h"),
            &fixture.root.join("p"),
        ))
        .unwrap()
    };
    assert_eq!(git(&["remote"]), "");
    assert_eq!(git(&["rev-parse", "dev"]).trim(), commit);
    let content = git(&["show", "dev:src/lib.rs"]);
    assert_eq!(content, CONTENT);
    accept_checked_merge(app, project, task, &commit, &content).await;
}

pub(super) async fn check(pool: &PgPool, project: Uuid, manager: Uuid, fake: &FakeRuntime) {
    assert_eq!(fake.recorded().sessions.len(), 2);
    let counts: (i64, i64, i64, i64, i64, i64) = sqlx::query_as(
        "SELECT (SELECT count(*) FROM environment_candidates),
                (SELECT count(*) FROM environment_deployments),
                (SELECT count(*) FROM environment_dispatch_claims),
                (SELECT count(*) FROM environment_deployment_events WHERE event_type='provider_dispatched'),
                (SELECT count(*) FROM environment_production_approvals),
                (SELECT count(*) FROM audit_events WHERE action='environment.deployment_requested'
                     AND length(metadata->>'request_sha256')=64)",
    ).fetch_one(pool).await.unwrap();
    assert_eq!(counts, (1, 2, 2, 2, 1, 2));
    let delivered: bool = sqlx::query_scalar(
        "SELECT EXISTS(SELECT FROM tasks t JOIN runs r ON r.task_id=t.id
         JOIN environment_candidate_tasks ct ON ct.task_id=t.id AND ct.merge_commit=r.merge_commit
         JOIN environment_candidates c ON c.id=ct.candidate_id AND c.project_id=t.project_id
         JOIN environment_deployments b ON b.id=c.promoted_deployment_id AND b.candidate_id=c.id
         JOIN environments be ON be.id=c.environment_id AND be.current_deployment_id=b.id
         JOIN environment_deployments p ON p.candidate_id=c.id AND p.snapshot->>'beta_deployment_id'=b.id::text
         JOIN environments pe ON pe.id=p.environment_id AND pe.current_deployment_id=p.id
         JOIN environment_production_approvals v ON v.deployment_id=p.id AND v.approver_id=$2
         WHERE t.project_id=$1 AND t.status='done' AND be.kind='beta' AND pe.kind='production'
           AND c.status='promoted' AND c.created_by=$2 AND p.approved_by=$2 AND pe.protected
           AND c.manifest#>>'{verification,tasks,0,task_revision}'=t.revision::text
           AND c.manifest#>>'{verification,environment_revision}'='1'
           AND b.status='succeeded' AND p.status='succeeded'
           AND p.confirmed_commit_sha=c.composed_commit_sha AND b.confirmed_commit_sha=c.composed_commit_sha
           AND b.snapshot->'manifest'=c.manifest AND p.snapshot->'manifest'=c.manifest
           AND v.reason='Verified the frozen beta')",
    ).bind(project).bind(manager).fetch_one(pool).await.unwrap();
    assert!(
        delivered,
        "the displayed versions must use the accepted merge and approved candidate"
    );
}
