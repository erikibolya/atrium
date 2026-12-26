//! AT-S16.2: observe an existing push pipeline through real, loopback-only HTTP.

use super::*;
use atrium_server::environments::provider::hmac_sha256_hex;
use atrium_server::environments::{GiteaActionsProvider, reconcile_once};
use p7_03_support::{Session, create_pat};
use tokio::sync::Notify;

const EVIDENCE_REF: &str = "secret://atrium/test-receipts";
const EVIDENCE_KEY: &str = "test-only-evidence-key-with-at-least-32-bytes";
const READ_REF: &str = "secret://atrium/test-actions-read";
pub(super) const READ_TOKEN: &str = "test-only-actions-reader";
const IMAGE: &str = "registry.example.test/org/web";

#[derive(Default)]
pub(super) struct Fixture {
    project: String,
    env: String,
    commit: String,
    run: i64,
    attempt: i64,
    fault: &'static str,
    requests: Vec<String>,
    scans: usize,
    receipts: usize,
    pause: Option<Arc<(Notify, Notify)>>,
}

fn digest(c: char) -> String {
    format!("sha256:{}", c.to_string().repeat(64))
}

pub(super) fn registry() -> EnvironmentProviderRegistry {
    EnvironmentProviderRegistry::with_gitea(GiteaActionsProvider::new(
        Some(Arc::new(ReqwestHttpTransport::new().unwrap())),
        Some(Arc::new(MapSecretResolver::new([
            (READ_REF.to_owned(), READ_TOKEN.to_owned()),
            (EVIDENCE_REF.to_owned(), EVIDENCE_KEY.to_owned()),
        ]))),
    ))
}

pub(super) fn gitea(state: &mut GiteaState, method: &Method, path: &str, uri: &str) -> Response {
    let f = &mut state.push;
    f.requests.push(format!("{method} {path}"));
    if method != Method::GET {
        return StatusCode::METHOD_NOT_ALLOWED.into_response();
    }
    let repo = json!({"full_name":"org/repo"});
    let ok = |value| status_json(StatusCode::OK, value);
    let completed = json!({"status":"completed","conclusion":"success"});
    if path.ends_with("/branches/dev") {
        let head = if f.fault == "moved" {
            MERGE_B
        } else {
            &f.commit
        };
        return ok(json!({"name":"dev","commit":{"id":head}}));
    }
    if path.ends_with("/workflows/ci.yml/runs") {
        f.scans += 1;
        if f.fault == "denied" {
            return status_json(StatusCode::FORBIDDEN, json!({"message":READ_TOKEN}));
        }
        if f.fault == "unavailable" {
            return StatusCode::SERVICE_UNAVAILABLE.into_response();
        }
        if ![
            "event=push",
            "branch=dev",
            &format!("head_sha={}", f.commit),
        ]
        .iter()
        .all(|v| uri.contains(v))
        {
            return StatusCode::BAD_REQUEST.into_response();
        }
        let mut run = json!({"id":f.run,"run_number":32,"run_attempt":f.attempt,
            "event":"push", "head_sha":f.commit, "head_branch":"dev",
            "path":"ci.yml@refs/heads/dev","repository":repo,"head_repository":repo,
            "status":"completed","conclusion":"success","html_url":"https://untrusted.invalid/?token=PRIVATE_SENTINEL"});
        let mut smoke = run.clone();
        smoke["event"] = json!("pull_request");
        smoke["id"] = json!(f.run + 1000);
        match f.fault {
            "smoke" => return ok(json!({"total_count":1,"workflow_runs":[smoke]})),
            "short" => run["head_sha"] = json!(&f.commit[..7]),
            "foreign" => run["repository"]["full_name"] = json!("other/repo"),
            "fork" => run["head_repository"]["full_name"] = json!("other/repo"),
            "no_origin" => run["head_repository"] = Value::Null,
            "workflow" => run["path"] = json!("other.yml@refs/heads/dev"),
            "different_branch" => run["head_branch"] = json!("beta"),
            "different_attempt" if f.scans > 1 => run["run_attempt"] = json!(f.attempt + 1),
            "bad_page" => return ok(json!({"total_count":3,"workflow_runs":[run,smoke]})),
            "paged" => {
                run.as_object_mut().unwrap().remove("head_repository");
                return ok(json!({"total_count":2,"workflow_runs":
                    if uri.contains("page=2") {vec![run]} else {vec![smoke]}}));
            }
            "older_green" => {
                let old = run.clone();
                run["run_attempt"] = json!(f.attempt + 1);
                run["status"] = json!("in_progress");
                run["conclusion"] = Value::Null;
                return ok(json!({"total_count":2,"workflow_runs":[run,old]}));
            }
            "pending" => {
                run["status"] = json!("in_progress");
                run["conclusion"] = Value::Null;
            }
            "netsdk" | "failed_ci" => run["conclusion"] = json!("failure"),
            _ => {}
        }
        return ok(json!({"total_count":2,"workflow_runs":[smoke,run]}));
    }
    if path.ends_with(&format!("/runs/{}/jobs", f.run)) {
        let mut publish = completed;
        publish["id"] = json!(f.run + 400);
        publish["run_id"] = json!(f.run);
        publish["run_attempt"] = json!(f.attempt);
        publish["head_sha"] = json!(f.commit);
        publish["head_branch"] = json!("dev");
        publish["name"] = json!("Publish image");
        match f.fault {
            "paged" => {
                let mut tests = publish.clone();
                tests["name"] = json!("Unit tests");
                tests["id"] = json!(f.run + 401);
                return ok(json!({"total_count":2,"jobs":
                    if uri.contains("page=2") {vec![publish]} else {vec![tests]}}));
            }
            "different_publish" if f.scans > 1 => publish["id"] = json!(f.run + 401),
            "withdrawn_publish" if f.scans > 1 => publish["conclusion"] = json!("cancelled"),
            "duplicate_job" => {
                let mut other = publish.clone();
                other["name"] = json!("Other job");
                return ok(json!({"total_count":2,"jobs":[other,publish]}));
            }
            "tests" => publish["name"] = json!("Unit tests"),
            "wrong_job" => publish["run_id"] = json!(f.run + 1),
            "wrong_attempt" => publish["run_attempt"] = json!(f.attempt + 1),
            "wrong_publish_sha" => publish["head_sha"] = json!(MERGE_A),
            "wrong_publish_branch" => publish["head_branch"] = json!("beta"),
            "skipped" => publish["conclusion"] = json!("skipped"),
            "netsdk" => publish["conclusion"] = json!("failure"),
            "ambiguous" => return ok(json!({"total_count":2,"jobs":[publish,publish]})),
            _ => {}
        }
        return ok(json!({"total_count":1,"jobs":[publish]}));
    }
    if path.ends_with(&format!("/jobs/{}/logs", f.run + 400)) {
        return "error NETSDK1152: PRIVATE_SENTINEL".into_response();
    }
    StatusCode::NOT_FOUND.into_response()
}

pub(super) async fn endpoint(
    State(state): State<Arc<Mutex<GiteaState>>>,
    request: AxumRequest,
) -> Response {
    let pause = if request.uri().path() == "/ready" {
        state.lock().unwrap().push.pause.take()
    } else {
        None
    };
    if let Some(pause) = pause {
        pause.0.notify_one();
        pause.1.notified().await;
    }
    let mut state = state.lock().unwrap();
    let base = state.base_url.clone();
    let f = &mut state.push;
    let path = request.uri().path();
    f.requests.push(format!("{} {path}", request.method()));
    if request.method() != Method::GET || request.headers().contains_key("authorization") {
        return StatusCode::FORBIDDEN.into_response();
    }
    match path {
        "/ready" => {
            if f.fault == "offline" {
                return StatusCode::SERVICE_UNAVAILABLE.into_response();
            }
            if f.fault == "unhealthy" {
                return status_json(StatusCode::OK, json!({"status":"unhealthy"}));
            }
            if f.fault == "failed_check" {
                return status_json(
                    StatusCode::OK,
                    json!({"status":"ok","checks":{"store":{"status":"offline"}}}),
                );
            }
            if f.fault == "nested_conflict" {
                return status_json(
                    StatusCode::OK,
                    json!({"status":"ok","checks":{"store":{"status":"ok","ready":false}}}),
                );
            }
            if f.fault == "bad_entry" {
                return status_json(
                    StatusCode::OK,
                    json!({"status":"Healthy","entries":{"database":{"status":"Degraded"}}}),
                );
            }
            if f.fault == "conflict" {
                return status_json(StatusCode::OK, json!({"status":"ok","ready":false}));
            }
            if f.fault == "redirect" {
                return axum::response::Redirect::temporary("/evidence").into_response();
            }
            if f.fault == "ready_blank" {
                return StatusCode::OK.into_response();
            }
            status_json(
                StatusCode::OK,
                json!({"status":"ok","database":"ok","storage":"ok"}),
            )
        }
        "/evidence" => {
            f.receipts += 1;
            let Some(challenge) = request
                .headers()
                .get("x-atrium-challenge")
                .and_then(|v| v.to_str().ok())
            else {
                return StatusCode::BAD_REQUEST.into_response();
            };
            let mut proof = json!({"version":1,"challenge":challenge,"project_id":f.project,
                "environment_id":f.env,"base_url":base,"repository":"org/repo","branch":"dev","workflow":"ci.yml",
                "commit":f.commit,"run_id":f.run,"run_attempt":f.attempt,"publish_job_id":f.run+400,
                "image_repository":IMAGE,"published_digest":digest('a'),"running_digest":digest('a'),
                "readiness_url":format!("{base}/ready"),
                "observed_at_ms":1_800_000_000_000_i64});
            match f.fault {
                "missing_target" => {
                    proof.as_object_mut().unwrap().remove("readiness_url");
                }
                "wrong_target" => proof["readiness_url"] = json!(format!("{base}/other")),
                "wrong_digest" => proof["running_digest"] = json!(digest('b')),
                "tag" => proof["published_digest"] = json!("dev-eeeeeee"),
                "stale" => proof["observed_at_ms"] = json!(0),
                "replay" => proof["challenge"] = json!("previous"),
                "wrong_environment" => proof["environment_id"] = json!(Uuid::now_v7()),
                "wrong_project" => proof["project_id"] = json!(Uuid::now_v7()),
                "wrong_build" => proof["commit"] = json!(MERGE_A),
                "wrong_registry" => {
                    proof["image_repository"] = json!("registry.example.test/other/app");
                }
                "wrong_run" => proof["run_id"] = json!(f.run - 1),
                "future" => proof["observed_at_ms"] = json!(1_800_000_060_000_i64),
                "wrong_source" => proof["base_url"] = json!("https://unrelated.invalid"),
                "other_publish" => proof["publish_job_id"] = json!(f.run + 401),
                "previous_receipt" => proof["run_attempt"] = json!(f.attempt - 1),
                "switched" if f.receipts > 1 => proof["running_digest"] = json!(digest('b')),
                "changed_digest" => {
                    proof["published_digest"] = json!(digest('c'));
                    proof["running_digest"] = json!(digest('c'));
                }
                _ => {}
            }
            let payload = proof.to_string();
            let key = if f.fault == "unsigned" {
                "wrong"
            } else {
                EVIDENCE_KEY
            };
            let signature = hmac_sha256_hex(
                key.as_bytes(),
                format!("atrium.push.v1\n{payload}").as_bytes(),
            );
            status_json(
                StatusCode::OK,
                json!({"payload":payload,"signature":format!("sha256={signature}")}),
            )
        }
        _ => StatusCode::NOT_FOUND.into_response(),
    }
}

fn config(base: &str) -> Value {
    json!({"name":"Alpha", "slug":"alpha","kind":"alpha","target_branch":"dev",
    "deploy_policy":"auto","url":base,"provider_config":{
        "provider":"gitea_actions","base_url":base,"repository":"org/repo","workflow":"ci.yml",
        "ref":"dev","secret_ref":READ_REF,"image_repository":IMAGE,
        "observe_push":{"publish_job":"Publish image","evidence_url":format!("{base}/evidence"),
             "readiness_url":format!("{base}/ready"),"secret_ref":EVIDENCE_REF}
    }})
}

async fn bind_reader(app: &TestApp, session: &Session, project: Uuid, base: &str) -> String {
    let result = send_json(
        app,
        Method::POST,
        &format!("/api/v1/projects/{project}/environment-secret-bindings"),
        session.mutation_headers(),
        Some(&json!({"provider":"gitea_actions","secret_ref":READ_REF,
            "destination":format!("{base}/org/repo")})),
    )
    .await;
    assert_eq!(result.status, StatusCode::OK, "{}", result.text);
    result.body["id"].as_str().unwrap().to_owned()
}

async fn bind_proof(app: &TestApp, session: &Session, project: Uuid, base: &str) -> String {
    let result = send_json(
        app,
        Method::POST,
        &format!("/api/v1/projects/{project}/environment-secret-bindings"),
        session.mutation_headers(),
        Some(
            &json!({"provider":"push_evidence","secret_ref":EVIDENCE_REF,
            "destination":format!("{base}/evidence")}),
        ),
    )
    .await;
    assert_eq!(result.status, StatusCode::OK, "{}", result.text);
    result.body["id"].as_str().unwrap().to_owned()
}

pub(super) async fn configure(
    app: &TestApp,
    session: &Session,
    project: Uuid,
    gitea: &MockGitea,
) -> String {
    bind_reader(app, session, project, &gitea.base_url).await;
    bind_proof(app, session, project, &gitea.base_url).await;
    let result = send_json(
        app,
        Method::POST,
        &format!("/api/v1/projects/{project}/environments"),
        session.mutation_headers(),
        Some(&config(&gitea.base_url)),
    )
    .await;
    assert_eq!(result.status, StatusCode::OK, "{}", result.text);
    let env = result.body["id"].as_str().unwrap().to_owned();
    let mut state = gitea.state.lock().unwrap();
    state.push.project = project.to_string();
    state.push.env.clone_from(&env);
    env
}

async fn setup(app: &TestApp, gitea: &MockGitea) -> (Uuid, Uuid, Session) {
    let owner = seed_account(&app.pool, "alpha@example.test", "owner").await;
    let project = seed_project(&app.pool, "alpha", "Alpha", owner).await;
    set_project_repository_url(&app.pool, project, &gitea.base_url).await;
    let session = login(app, "alpha@example.test").await;
    create_binding(app, &session, project, &gitea.base_url).await;
    let result = patch_project_settings(
        app,
        &session,
        project,
        protected_settings(&gitea.base_url, false),
    )
    .await;
    assert_eq!(result.status, StatusCode::OK, "{}", result.text);
    (project, owner, session)
}

#[tokio::test]
async fn observation_requires_an_owner_session_and_both_exact_bindings_and_disables_dispatch() {
    let Some(db) = migrated_test_db_or_skip("push_owner").await else {
        return;
    };
    let gitea = MockGitea::start().await;
    let app = TestApp::new_with_providers_and_gitea(&db, now(), registry(), gitea_client());
    let (project, owner, session) = setup(&app, &gitea).await;
    let manager = seed_account(&app.pool, "mgr@example.test", "member").await;
    add_membership(&app.pool, project, manager, "manager", owner).await;
    let mgr = login(&app, "mgr@example.test").await;
    let (token, _) = create_pat(
        &app.pool,
        owner,
        &[project],
        &["environment:manage"],
        false,
        "alpha",
    )
    .await;
    let path = format!("/api/v1/projects/{project}/environments");
    let body = config(&gitea.base_url);
    let missing = send_json(
        &app,
        Method::POST,
        &path,
        session.mutation_headers(),
        Some(&body),
    )
    .await;
    assert_eq!(missing.status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(
        missing.body["error"]["details"]["issues"][0]["code"],
        "secret_binding_required"
    );
    let env = configure(&app, &session, project, &gitea).await;
    let mut shared_credential = body.clone();
    shared_credential["slug"] = json!("shared-token");
    shared_credential["provider_config"]["secret_ref"] = json!(SECRET_REF);
    let rejected = send_json(
        &app,
        Method::POST,
        &path,
        session.mutation_headers(),
        Some(&shared_credential),
    )
    .await;
    assert_eq!(
        rejected.status,
        StatusCode::UNPROCESSABLE_ENTITY,
        "the observer must have its own read-only reference, separate from PR writes"
    );
    // Give each alias a real binding: a rejection due to a missing grant would
    // not exercise the separation of read, PR and evidence permissions.
    for (field, alias, provider, target) in [
        (
            "/provider_config/secret_ref",
            "secret://atrium/gitea_token",
            "gitea_actions",
            "org/repo",
        ),
        (
            "/provider_config/observe_push/secret_ref",
            "env://ATRIUM_SECRET_ATRIUM_GITEA_TOKEN",
            "push_evidence",
            "evidence",
        ),
        (
            "/provider_config/observe_push/secret_ref",
            "secret://atrium/test_actions_read",
            "push_evidence",
            "evidence",
        ),
    ] {
        let binding = send_json(
            &app,
            Method::POST,
            &format!("/api/v1/projects/{project}/environment-secret-bindings"),
            session.mutation_headers(),
            Some(&json!({"provider":provider,"secret_ref":alias,
                "destination":format!("{}/{target}",gitea.base_url)})),
        )
        .await;
        assert_eq!(binding.status, StatusCode::OK, "{}", binding.text);
        let mut aliased = body.clone();
        aliased["slug"] = json!("shared-alias");
        *aliased.pointer_mut(field).unwrap() = json!(alias);
        let result = send_json(
            &app,
            Method::POST,
            &path,
            session.mutation_headers(),
            Some(&aliased),
        )
        .await;
        assert_eq!(result.status, StatusCode::UNPROCESSABLE_ENTITY, "{field}");
        assert_ne!(
            result.body["error"]["details"]["issues"][0]["code"],
            "secret_binding_required"
        );
    }
    for headers in [mgr.mutation_headers(), bearer_headers(&token)] {
        let denied = send_json(&app, Method::POST, &path, headers.clone(), Some(&body)).await;
        assert_eq!(denied.status, StatusCode::FORBIDDEN, "{}", denied.text);
        let denied = send_json(
            &app,
            Method::PATCH,
            &format!("{path}/{env}"),
            headers.clone(),
            Some(&json!({"provider_config":{"provider":"gitea_actions","repository":"org/repo"}})),
        )
        .await;
        assert_eq!(denied.status, StatusCode::FORBIDDEN, "{}", denied.text);
        let denied = send(
            &app,
            Method::DELETE,
            &format!("{path}/{env}"),
            headers,
            None,
        )
        .await;
        assert_eq!(denied.status, StatusCode::FORBIDDEN, "{}", denied.text);
    }
    for (field, invalid) in [
        (
            "/provider_config/observe_push/readiness_url",
            "https://elsewhere.example.test/ready",
        ),
        (
            "/provider_config/observe_push/evidence_url",
            "https://user:PRIVATE_SENTINEL@host.invalid/evidence",
        ),
        ("/provider_config/observe_push/secret_ref", READ_REF),
        (
            "/provider_config/image_repository",
            "registry.example.test/org/web:dev",
        ),
        ("/provider_config/workflow", "../secret.yml"),
        ("/provider_config/repository", "other/repo"),
        ("/provider_config/ref", "feature"),
        ("/target_branch", "release"),
        ("/deploy_policy", "manual"),
    ] {
        let mut bad = body.clone();
        *bad.pointer_mut(field).unwrap() = json!(invalid);
        let denied = send_json(
            &app,
            Method::POST,
            &path,
            session.mutation_headers(),
            Some(&bad),
        )
        .await;
        assert_eq!(
            denied.status,
            StatusCode::UNPROCESSABLE_ENTITY,
            "{field}: {}",
            denied.text
        );
        assert!(!denied.text.contains("PRIVATE_SENTINEL"));
    }
    let denied = send_json(
        &app,
        Method::POST,
        &format!("{path}/{env}/deployments"),
        session.mutation_headers(),
        Some(&json!({"source_type":"commit","commit_sha":MERGE_A})),
    )
    .await;
    assert_eq!(denied.status, StatusCode::CONFLICT, "{}", denied.text);
    assert_eq!(
        gitea.state.lock().unwrap().push.requests,
        Vec::<String>::new()
    );
}

pub(super) fn run(gitea: &MockGitea, commit: &str, id: i64) {
    let mut state = gitea.state.lock().unwrap();
    state.push.run = id;
    state.push.attempt = 1;
    commit.clone_into(&mut state.push.commit);
    state.push.fault = "";
    state.push.scans = 0;
    state.push.receipts = 0;
}

pub(super) async fn summary(app: &TestApp, session: &Session, task: Uuid) -> Value {
    let result = send(
        app,
        Method::GET,
        &format!("/api/v1/tasks/{task}/deployments"),
        session.read_headers(),
        None,
    )
    .await;
    assert_eq!(result.status, StatusCode::OK, "{}", result.text);
    assert!(!result.text.contains("PRIVATE_SENTINEL"));
    result.body
}

async fn merge(
    worker: &WorkerHttp<'_>,
    session: &Session,
    project: Uuid,
    gitea: &MockGitea,
    base: &str,
    local: &str,
    remote: &str,
) -> Uuid {
    let app = worker.app;
    let (task, task_run) = seed_verified_merge_with_evidence(
        &app.pool,
        project,
        "Alpha change",
        local,
        base,
        local,
        Some(0),
        Some("approve"),
    )
    .await;
    let job = enqueue_sync(
        &app.pool,
        project,
        task,
        task_run,
        session.account_id,
        local,
    )
    .await;
    let dispatch = worker.claim().await.unwrap();
    let branch = dispatch["integration_branch"].as_str().unwrap();
    gitea.set_branch_head(branch, local);
    let pushed = worker
        .submit(
            &job,
            &dispatch,
            json!({"status":"awaiting_merge","remote_ref":format!("refs/heads/{branch}"),
        "remote_head":local,"integration_branch":branch,"local_merge_commit":local}),
        )
        .await;
    assert_eq!(pushed.status, StatusCode::OK, "{}", pushed.text);
    gitea.mark_merged(
        pushed.body["job"]["pull_request_number"].as_u64().unwrap(),
        remote,
    );
    let merged = send_json(
        app,
        Method::POST,
        "/api/v1/ops/updates/checkout-sync/reconcile",
        session.mutation_headers(),
        Some(&json!({})),
    )
    .await;
    assert_eq!(merged.status, StatusCode::OK, "{}", merged.text);
    let verify = worker.claim().await.unwrap();
    assert_eq!(verify["sync_phase"], "verify_merge");
    reconcile_once(&app.state).await.unwrap();
    assert!(
        summary(app, session, task).await["push_observations"]
            .as_array()
            .is_none_or(Vec::is_empty)
    );
    let result = json!({"status":"succeeded","remote_ref":"refs/heads/dev","remote_head":remote,"integration_branch":branch,
        "local_merge_commit":local,"remote_merge_commit":remote,"ancestry_verified":true});
    for _ in 0..2 {
        let response = worker.submit(&job, &verify, result.clone()).await;
        assert_eq!(response.status, StatusCode::OK, "{}", response.text);
        assert_eq!(response.body["status"], "succeeded");
    }
    task
}

#[tokio::test]
async fn observes_push_ci_publish_signed_digest_and_readiness_without_dispatch() {
    let Some(db) = migrated_test_db_or_skip("push_proof").await else {
        return;
    };
    let gitea = MockGitea::start().await;
    let app = TestApp::new_with_providers_and_gitea(&db, now(), registry(), gitea_client());
    let (project, owner, session) = setup(&app, &gitea).await;
    let env = configure(&app, &session, project, &gitea).await;
    let worker = worker_http(&app, &app.pool, project, owner).await;
    let task = merge(
        &worker,
        &session,
        project,
        &gitea,
        &"0".repeat(40),
        MERGE_A,
        REMOTE_MERGE_A,
    )
    .await;
    run(&gitea, REMOTE_MERGE_A, 101);
    assert_eq!(
        gitea.state.lock().unwrap().push.requests,
        Vec::<String>::new()
    );
    let initial = summary(&app, &session, task).await;
    assert_eq!(initial["push_observations"][0]["stage"], "push_ci");
    assert_eq!(initial["deployed"], false);
    for (fault, stage, reason) in [
        ("smoke", "push_ci", "waiting_for_push"),
        ("short", "push_ci", "waiting_for_push"),
        ("foreign", "push_ci", "waiting_for_push"),
        ("fork", "push_ci", "waiting_for_push"),
        ("no_origin", "push_ci", "waiting_for_push"),
        ("different_branch", "push_ci", "waiting_for_push"),
        ("bad_page", "push_ci", "provider_mismatch"),
        ("workflow", "push_ci", "waiting_for_push"),
        ("pending", "push_ci", "ci_pending"),
        ("denied", "push_ci", "access_denied"),
        ("unavailable", "push_ci", "provider_unavailable"),
        ("netsdk", "publish", "netsdk1152"),
        ("failed_ci", "publish", "ci_failed"),
        ("tests", "publish", "publish_missing"),
        ("skipped", "publish", "publish_failed"),
        ("wrong_job", "publish", "publish_mismatch"),
        ("wrong_attempt", "publish", "publish_mismatch"),
        ("wrong_publish_sha", "publish", "publish_mismatch"),
        ("wrong_publish_branch", "publish", "publish_mismatch"),
        ("ambiguous", "publish", "publish_mismatch"),
        ("unsigned", "activation", "invalid_evidence"),
        ("stale", "activation", "invalid_evidence"),
        ("future", "activation", "invalid_evidence"),
        ("wrong_source", "activation", "invalid_evidence"),
        ("other_publish", "activation", "invalid_evidence"),
        ("previous_receipt", "activation", "invalid_evidence"),
        ("replay", "activation", "invalid_evidence"),
        ("wrong_environment", "activation", "invalid_evidence"),
        ("wrong_target", "activation", "invalid_evidence"),
        ("missing_target", "activation", "invalid_evidence"),
        ("wrong_project", "activation", "invalid_evidence"),
        ("wrong_build", "activation", "invalid_evidence"),
        ("wrong_run", "activation", "invalid_evidence"),
        ("wrong_registry", "activation", "invalid_evidence"),
        ("tag", "activation", "invalid_evidence"),
        ("wrong_digest", "activation", "digest_mismatch"),
        ("changed_digest", "activation", "digest_changed"),
        ("offline", "readiness", "provider_unavailable"),
        ("unhealthy", "readiness", "not_ready"),
        ("failed_check", "readiness", "not_ready"),
        ("nested_conflict", "readiness", "not_ready"),
        ("bad_entry", "readiness", "not_ready"),
        ("conflict", "readiness", "not_ready"),
        ("redirect", "readiness", "provider_unavailable"),
        ("ready_blank", "readiness", "not_ready"),
        ("switched", "activation", "digest_mismatch"),
        ("moved", "push_ci", "branch_changed"),
    ] {
        run(&gitea, REMOTE_MERGE_A, 101);
        gitea.state.lock().unwrap().push.fault = fault;
        let sweep = reconcile_once(&app.state).await.unwrap();
        assert_eq!(sweep.failed_environments, 0);
        let result = summary(&app, &session, task).await;
        assert_eq!(result["deployed"], false, "{fault}");
        let progress = &result["push_observations"][0];
        assert_eq!(progress["stage"], stage, "{fault}: {progress}");
        assert_eq!(progress["reason"], reason, "{fault}: {progress}");
        assert_eq!(progress["commit_sha"], REMOTE_MERGE_A);
    }
    let audits = audit_count(&app.pool, project, "environment.push_observed").await;
    assert!(audits > 6);
    reconcile_once(&app.state).await.unwrap();
    assert_eq!(
        audit_count(&app.pool, project, "environment.push_observed").await,
        audits
    );
    gitea.state.lock().unwrap().push.fault = "paged";
    let (a, b) = tokio::join!(reconcile_once(&app.state), reconcile_once(&app.state));
    assert_eq!(
        a.unwrap().confirmed_deployments + b.unwrap().confirmed_deployments,
        1
    );
    let confirmed = summary(&app, &session, task).await;
    assert_eq!(confirmed["deployed"], true, "{confirmed}");
    assert_eq!(confirmed["deployments"][0]["commit_sha"], REMOTE_MERGE_A);
    let current = send(
        &app,
        Method::GET,
        &format!("/api/v1/projects/{project}/environments/{env}"),
        session.read_headers(),
        None,
    )
    .await;
    assert_eq!(
        current.body["current_deployment"]["confirmed_commit_sha"],
        REMOTE_MERGE_A
    );
    assert_eq!(
        current.body["push_observation"]["image_digest"],
        digest('a')
    );
    let previous = current.body["current_deployment_id"].clone();
    assert!(previous.is_string());
    let rollback = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{project}/environments/{env}/rollback"),
        session.mutation_headers(),
        Some(&json!({"target_deployment_id":previous})),
    )
    .await;
    assert_eq!(rollback.status, StatusCode::CONFLICT, "{}", rollback.text);
    let second = merge(
        &worker,
        &session,
        project,
        &gitea,
        MERGE_A,
        MERGE_B,
        REMOTE_MERGE_B,
    )
    .await;
    run(&gitea, REMOTE_MERGE_B, 102);
    gitea.state.lock().unwrap().push.fault = "wrong_digest";
    reconcile_once(&app.state).await.unwrap();
    assert_eq!(summary(&app, &session, second).await["deployed"], false);
    assert_eq!(
        summary(&app, &session, task).await["deployments"][0]["deployment_id"],
        previous
    );
    gitea.state.lock().unwrap().push.fault = "";
    reconcile_once(&app.state).await.unwrap();
    reconcile_once(&app.state).await.unwrap();
    for included in [task, second] {
        let next = summary(&app, &session, included).await;
        assert_eq!(
            next["deployments"][0]["commit_sha"], REMOTE_MERGE_B,
            "{next}"
        );
        assert_eq!(next["deployed"], true);
    }
    let rows: Vec<String> =
        sqlx::query_scalar("SELECT row_to_json(d)::text FROM environment_deployments d")
            .fetch_all(&app.pool)
            .await
            .unwrap();
    assert_eq!(rows.len(), 2);
    let history: Vec<String>=sqlx::query_scalar("SELECT metadata::text FROM audit_events UNION ALL SELECT payload::text FROM environment_deployment_events UNION ALL SELECT payload::text FROM events").fetch_all(&app.pool).await.unwrap();
    for text in rows.iter().chain(&history) {
        for forbidden in [
            GITEA_SECRET,
            READ_TOKEN,
            EVIDENCE_KEY,
            "PRIVATE_SENTINEL",
            "untrusted.invalid",
            "workflow_dispatch",
        ] {
            assert!(!text.contains(forbidden));
        }
    }
    assert!(
        gitea
            .state
            .lock()
            .unwrap()
            .push
            .requests
            .iter()
            .all(|request| request.starts_with("GET "))
    );
}

#[tokio::test]
async fn recheck_pins_the_latest_seen_attempt_even_when_the_provider_later_lags() {
    let Some(db) = migrated_test_db_or_skip("push_attempt_pin").await else {
        return;
    };
    let gitea = MockGitea::start().await;
    let app = TestApp::new_with_providers_and_gitea(&db, now(), registry(), gitea_client());
    let (project, owner, session) = setup(&app, &gitea).await;
    let env = configure(&app, &session, project, &gitea).await;
    let worker = worker_http(&app, &app.pool, project, owner).await;
    let task = merge(
        &worker,
        &session,
        project,
        &gitea,
        &"0".repeat(40),
        MERGE_A,
        REMOTE_MERGE_A,
    )
    .await;
    run(&gitea, REMOTE_MERGE_A, 101);
    gitea.state.lock().unwrap().push.fault = "different_attempt";
    assert_eq!(
        reconcile_once(&app.state)
            .await
            .unwrap()
            .confirmed_deployments,
        0
    );
    let pending = summary(&app, &session, task).await;
    assert_eq!(pending["deployed"], false);
    let observation = &pending["push_observations"][0];
    assert_eq!(observation["stage"], "push_ci");
    assert_eq!(observation["reason"], "ci_pending");
    assert_eq!(observation["commit_sha"], REMOTE_MERGE_A);
    assert_eq!(observation["run_attempt"], 2);
    assert_eq!(
        observation["external_run_url"],
        format!("{}/org/repo/actions/runs/101/attempts/2", gitea.base_url)
    );
    assert!(observation["image_digest"].is_null());

    run(&gitea, REMOTE_MERGE_A, 101);
    assert_eq!(
        reconcile_once(&app.state)
            .await
            .unwrap()
            .confirmed_deployments,
        0
    );
    let stale = summary(&app, &session, task).await;
    assert_eq!(stale["push_observations"][0]["reason"], "provider_mismatch");
    assert_eq!(stale["push_observations"][0]["run_attempt"], 2);
    assert_eq!(gitea.state.lock().unwrap().push.receipts, 0);
    gitea.state.lock().unwrap().push.attempt = 2;
    assert_eq!(
        reconcile_once(&app.state)
            .await
            .unwrap()
            .confirmed_deployments,
        1
    );
    let result = send(
        &app,
        Method::GET,
        &format!("/api/v1/projects/{project}/environments/{env}"),
        session.read_headers(),
        None,
    )
    .await;
    assert_eq!(result.status, StatusCode::OK, "{}", result.text);
    assert_eq!(
        result.body["current_deployment"]["external_run_url"],
        format!("{}/org/repo/actions/runs/101/attempts/2", gitea.base_url)
    );
    assert_eq!(result.body["push_observation"]["run_attempt"], 2);
}

#[tokio::test]
async fn duplicate_changed_or_withdrawn_publish_evidence_blocks_confirmation() {
    let Some(db) = migrated_test_db_or_skip("push_job_recheck").await else {
        return;
    };
    let gitea = MockGitea::start().await;
    let app = TestApp::new_with_providers_and_gitea(&db, now(), registry(), gitea_client());
    let (project, owner, session) = setup(&app, &gitea).await;
    configure(&app, &session, project, &gitea).await;
    let worker = worker_http(&app, &app.pool, project, owner).await;
    let task = merge(
        &worker,
        &session,
        project,
        &gitea,
        &"0".repeat(40),
        MERGE_A,
        REMOTE_MERGE_A,
    )
    .await;
    for (fault, reason) in [
        ("different_publish", "publish_mismatch"),
        ("withdrawn_publish", "publish_failed"),
        ("duplicate_job", "publish_mismatch"),
    ] {
        run(&gitea, REMOTE_MERGE_A, 101);
        gitea.state.lock().unwrap().push.fault = fault;
        assert_eq!(
            reconcile_once(&app.state)
                .await
                .unwrap()
                .confirmed_deployments,
            0,
            "{fault}"
        );
        let current = summary(&app, &session, task).await;
        assert_eq!(current["deployed"], false);
        assert_eq!(current["push_observations"][0]["stage"], "publish");
        assert_eq!(current["push_observations"][0]["reason"], reason);
    }
    let deployments: i64 = sqlx::query_scalar("SELECT count(*) FROM environment_deployments")
        .fetch_one(&app.pool)
        .await
        .unwrap();
    assert_eq!(deployments, 0);
    run(&gitea, REMOTE_MERGE_A, 101);
    gitea.state.lock().unwrap().push.fault = "paged";
    assert_eq!(
        reconcile_once(&app.state)
            .await
            .unwrap()
            .confirmed_deployments,
        1
    );
    assert_eq!(summary(&app, &session, task).await["deployed"], true);
}

#[tokio::test]
async fn newer_verified_build_overtakes_unpublished_work_and_does_not_regress() {
    let Some(db) = migrated_test_db_or_skip("push_overtake").await else {
        return;
    };
    let gitea = MockGitea::start().await;
    let app = TestApp::new_with_providers_and_gitea(&db, now(), registry(), gitea_client());
    let (project, owner, session) = setup(&app, &gitea).await;
    configure(&app, &session, project, &gitea).await;
    let worker = worker_http(&app, &app.pool, project, owner).await;
    let first = merge(
        &worker,
        &session,
        project,
        &gitea,
        &"0".repeat(40),
        MERGE_A,
        REMOTE_MERGE_A,
    )
    .await;
    run(&gitea, REMOTE_MERGE_A, 101);
    gitea.state.lock().unwrap().push.fault = "smoke";
    let second = merge(
        &worker,
        &session,
        project,
        &gitea,
        REMOTE_MERGE_A,
        MERGE_B,
        REMOTE_MERGE_B,
    )
    .await;
    run(&gitea, REMOTE_MERGE_B, 102);
    gitea.state.lock().unwrap().push.fault = "older_green";
    assert_eq!(
        reconcile_once(&app.state)
            .await
            .unwrap()
            .confirmed_deployments,
        0
    );
    assert_eq!(
        summary(&app, &session, second).await["push_observations"][0]["run_attempt"],
        2
    );
    gitea.state.lock().unwrap().push.fault = "";
    assert_eq!(
        reconcile_once(&app.state)
            .await
            .unwrap()
            .confirmed_deployments,
        0
    );
    gitea.state.lock().unwrap().push.attempt = 2;
    assert_eq!(
        reconcile_once(&app.state)
            .await
            .unwrap()
            .confirmed_deployments,
        1
    );
    let calls = gitea.request_count();
    run(&gitea, REMOTE_MERGE_A, 103);
    assert_eq!(
        reconcile_once(&app.state)
            .await
            .unwrap()
            .confirmed_deployments,
        0
    );
    assert_eq!(
        gitea.request_count(),
        calls,
        "superseded observations are terminal"
    );
    for task in [first, second] {
        let view = summary(&app, &session, task).await;
        assert_eq!(
            view["deployments"][0]["commit_sha"], REMOTE_MERGE_B,
            "{view}"
        );
        assert!(
            view["push_observations"]
                .as_array()
                .is_none_or(Vec::is_empty)
        );
    }
    let states: Vec<(String, Option<String>)> = sqlx::query_as(
        "SELECT stage,reason FROM environment_push_observations ORDER BY local_commit",
    )
    .fetch_all(&app.pool)
    .await
    .unwrap();
    assert_eq!(
        states,
        vec![
            ("superseded".into(), Some("newer_build".into())),
            ("confirmed".into(), None)
        ]
    );
}

#[tokio::test]
async fn observing_stops_on_revocation_preview_or_changed_destination_and_is_project_scoped() {
    let Some(db) = migrated_test_db_or_skip("push_revoked").await else {
        return;
    };
    let gitea = MockGitea::start().await;
    let app = TestApp::new_with_providers_and_gitea(&db, now(), registry(), gitea_client());
    let (project, owner, session) = setup(&app, &gitea).await;
    let env = configure(&app, &session, project, &gitea).await;
    let worker = worker_http(&app, &app.pool, project, owner).await;
    let task = merge(
        &worker,
        &session,
        project,
        &gitea,
        &"0".repeat(40),
        MERGE_A,
        REMOTE_MERGE_A,
    )
    .await;
    run(&gitea, REMOTE_MERGE_A, 101);
    let other = seed_project(&app.pool, "beta", "Beta", owner).await;
    bind_proof(&app, &session, other, &gitea.base_url).await;
    let (token, _) = create_pat(
        &app.pool,
        owner,
        &[other],
        &["task:read", "environment:read"],
        false,
        "other",
    )
    .await;
    for path in [
        format!("/api/v1/tasks/{task}/deployments"),
        format!("/api/v1/projects/{project}/environments/{env}"),
    ] {
        let response = send(&app, Method::GET, &path, bearer_headers(&token), None).await;
        assert!(matches!(
            response.status,
            StatusCode::FORBIDDEN | StatusCode::NOT_FOUND
        ));
        assert!(!response.text.contains(REMOTE_MERGE_A));
    }
    let id:Uuid=sqlx::query_scalar("SELECT id FROM environment_secret_bindings WHERE project_id=$1 AND provider='push_evidence'")
        .bind(project).fetch_one(&app.pool).await.unwrap();
    let revoked = send(
        &app,
        Method::DELETE,
        &format!("/api/v1/projects/{project}/environment-secret-bindings/{id}"),
        session.mutation_headers(),
        None,
    )
    .await;
    assert_eq!(revoked.status, StatusCode::NO_CONTENT);
    assert_eq!(
        reconcile_once(&app.state)
            .await
            .unwrap()
            .confirmed_deployments,
        0
    );
    assert_eq!(
        summary(&app, &session, task).await["push_observations"][0]["reason"],
        "access_denied"
    );
    bind_proof(&app, &session, project, &gitea.base_url).await;
    sqlx::query("INSERT INTO project_loops(project_id,only_generation_job_id,generation_attempts_used)
        VALUES ($1,$2,0) ON CONFLICT(project_id) DO UPDATE SET only_generation_job_id=$2,generation_attempts_used=0")
        .bind(project).bind(Uuid::now_v7()).execute(&app.pool).await.unwrap();
    assert_eq!(
        reconcile_once(&app.state).await.unwrap().polled_deployments,
        0
    );
    sqlx::query("UPDATE project_loops SET only_generation_job_id=NULL,generation_attempts_used=NULL WHERE project_id=$1")
        .bind(project).execute(&app.pool).await.unwrap();
    let mut changed = config(&gitea.base_url)["provider_config"].clone();
    changed["image_repository"] = json!("registry.example.test/org/replacement");
    let path = format!("/api/v1/projects/{project}/environments/{env}");
    let edited = send_json(
        &app,
        Method::PATCH,
        &path,
        session.mutation_headers(),
        Some(&json!({"provider_config":changed, "expected_revision":1})),
    )
    .await;
    assert_eq!(edited.status, StatusCode::OK, "{}", edited.text);
    assert!(edited.body["push_observation"].is_null());
    assert_eq!(
        reconcile_once(&app.state).await.unwrap().polled_deployments,
        0
    );
    assert_eq!(
        gitea.state.lock().unwrap().push.requests,
        Vec::<String>::new()
    );
    let retired: (String, String) =
        sqlx::query_as("SELECT stage,reason FROM environment_push_observations")
            .fetch_one(&app.pool)
            .await
            .unwrap();
    assert_eq!(retired, ("superseded".into(), "target_changed".into()));
}

#[tokio::test]
async fn independent_acceptance_uses_remote_build_and_rechecks_every_original_local_revision() {
    let Some(db) = migrated_test_db_or_skip("push_acceptance").await else {
        return;
    };
    let gitea = MockGitea::start().await;
    let app = TestApp::new_with_providers_and_gitea(&db, now(), registry(), gitea_client());
    let (project, owner, session) = setup(&app, &gitea).await;
    configure(&app, &session, project, &gitea).await;
    let worker = worker_http(&app, &app.pool, project, owner).await;
    let first = merge(
        &worker,
        &session,
        project,
        &gitea,
        &"0".repeat(40),
        MERGE_A,
        REMOTE_MERGE_A,
    )
    .await;
    run(&gitea, REMOTE_MERGE_A, 101);
    let task = merge(
        &worker,
        &session,
        project,
        &gitea,
        MERGE_A,
        MERGE_B,
        REMOTE_MERGE_B,
    )
    .await;
    let version = Uuid::now_v7();
    let service = json!({"environment":"alpha","operation":"ledger.read","import":false});
    let checks = json!([{"key":"read","source":"read","initial":"None","expected":"Two","test":"Read","owners":[],"service":service}]);
    sqlx::query("UPDATE tasks SET status='blocked',needs_attention_reason='goal_external_dependency' WHERE id=$1")
        .bind(task).execute(&app.pool).await.unwrap();
    sqlx::query("INSERT INTO goal_acceptance_plans(version,task_id,project_id,original,checks,children,created_at,
        build_commit,requested_at,requested_revision,required_commits)
        VALUES ($1,$2,$3,'{}',$4,'{}',$5,$6,$5,1,$7)")
        .bind(version).bind(task).bind(project).bind(checks).bind(now()).bind(MERGE_B)
        .bind(vec![MERGE_A]).execute(&app.pool).await.unwrap();
    let (token, _) = create_pat(
        &app.pool,
        owner,
        &[project],
        &["acceptance:verify"],
        false,
        "verify",
    )
    .await;
    let path = format!("/api/v1/projects/{project}/acceptance");
    let before = send(&app, Method::GET, &path, bearer_headers(&token), None).await;
    assert_eq!(before.status, StatusCode::OK, "{}", before.text);
    assert!(before.body["items"][0]["checks"][0]["deployment_id"].is_null());
    run(&gitea, REMOTE_MERGE_B, 102);
    assert_eq!(
        reconcile_once(&app.state)
            .await
            .unwrap()
            .confirmed_deployments,
        1
    );
    let task_summary = summary(&app, &session, task).await;
    assert_eq!(task_summary["deployed"], true);
    assert_eq!(task_summary["task_status"], "blocked");
    let deployment = &task_summary["deployments"][0]["deployment_id"];
    let pending = send(&app, Method::GET, &path, bearer_headers(&token), None).await;
    let item = &pending.body["items"][0];
    assert_eq!(item["build_commit"], MERGE_B);
    assert_eq!(item["required_commits"], json!([MERGE_A]));
    assert_eq!(item["checks"][0]["deployment_id"], *deployment, "{item}");
    assert_eq!(item["checks"][0]["deployment_commit"], REMOTE_MERGE_B);
    let report_path = format!("/api/v1/tasks/{task}/acceptance");
    let report = json!({"version":version,"expected_revision":item["revision"],"build_commit":REMOTE_MERGE_B,
        "check_key":"read","observed_at_ms":now().unix_timestamp()*1000,"result":"passed","assertions":1,
        "service":service,"data_at_ms":now().unix_timestamp()*1000,"deployment_id":deployment,
        "included_commits":[MERGE_A,MERGE_B],"evidence":format!("sha256:{}","e".repeat(64))});
    for (field, value) in [
        ("included_commits", json!([MERGE_A])),
        ("included_commits", json!([MERGE_B])),
        ("build_commit", json!(MERGE_B)),
        ("build_commit", json!(REMOTE_MERGE_A)),
        ("deployment_id", json!(Uuid::now_v7())),
    ] {
        let mut bad = report.clone();
        bad[field] = value;
        let rejected = send_json(
            &app,
            Method::POST,
            &report_path,
            bearer_headers(&token),
            Some(&bad),
        )
        .await;
        assert_eq!(
            rejected.status,
            StatusCode::CONFLICT,
            "{field}: {}",
            rejected.text
        );
    }
    // Drop the ancestry edge, without changing either SHA being reported.
    sqlx::query("UPDATE checkout_sync_jobs SET result=result-'ancestry_verified' WHERE task_id=$1")
        .bind(first)
        .execute(&app.pool)
        .await
        .unwrap();
    let stale = send(&app, Method::GET, &path, bearer_headers(&token), None).await;
    assert!(stale.body["items"][0]["checks"][0]["deployment_id"].is_null());
    let denied = send_json(
        &app,
        Method::POST,
        &report_path,
        bearer_headers(&token),
        Some(&report),
    )
    .await;
    assert_eq!(denied.status, StatusCode::CONFLICT);
    sqlx::query("UPDATE checkout_sync_jobs SET result=result||'{\"ancestry_verified\":true}' WHERE task_id=$1")
        .bind(first).execute(&app.pool).await.unwrap();
    let accepted = send_json(
        &app,
        Method::POST,
        &report_path,
        bearer_headers(&token),
        Some(&report),
    )
    .await;
    assert_eq!(accepted.status, StatusCode::OK, "{}", accepted.text);
    assert_eq!(accepted.body["status"], "done");
    let persisted:(String,Vec<String>,String,i32)=sqlx::query_as(
        "SELECT a.build_commit,a.required_commits,r.observation->>'build_commit',t.attempts_used
         FROM goal_acceptance_plans a JOIN goal_acceptance_reports r USING(version)
         JOIN tasks t ON t.id=a.task_id WHERE a.version=$1 AND a.accepted_at IS NOT NULL AND t.status='done'")
        .bind(version).fetch_one(&app.pool).await.unwrap();
    assert_eq!(
        persisted,
        (
            MERGE_B.into(),
            vec![MERGE_A.into()],
            REMOTE_MERGE_B.into(),
            1
        )
    );
}

#[tokio::test]
async fn edit_tagged_environment_to_observe_and_leave_safely_after_revocation() {
    let Some(db) = migrated_test_db_or_skip("push_toggle").await else {
        return;
    };
    let gitea = MockGitea::start().await;
    let app = TestApp::new_with_providers_and_gitea(&db, now(), registry(), gitea_client());
    let (project, _, session) = setup(&app, &gitea).await;
    bind_reader(&app, &session, project, &gitea.base_url).await;
    let binding = bind_proof(&app, &session, project, &gitea.base_url).await;
    let mut body = config(&gitea.base_url);
    body["provider_config"]["candidate_workflow"] = json!("build.yml");
    let observer = body["provider_config"].clone();
    body["provider_config"]
        .as_object_mut()
        .unwrap()
        .remove("observe_push");
    body["target_tag"] = json!("build-1");
    body["deploy_policy"] = json!("manual");
    let base = format!("/api/v1/projects/{project}/environments");
    let created = send_json(
        &app,
        Method::POST,
        &base,
        session.mutation_headers(),
        Some(&body),
    )
    .await;
    assert_eq!(created.status, StatusCode::OK, "{}", created.text);
    let path = format!("{base}/{}", created.body["id"].as_str().unwrap());
    let enabled=send_json(&app,Method::PATCH,&path,session.mutation_headers(),
        Some(&json!({"target_tag":null,"deploy_policy":"auto","provider_config":observer,"expected_revision":1}))).await;
    assert_eq!(enabled.status, StatusCode::OK, "{}", enabled.text);
    assert!(enabled.body["target_tag"].is_null());
    assert_eq!(enabled.body["target_branch"], "dev");
    assert_eq!(
        enabled.body["provider_config"]["candidate_workflow"],
        "build.yml"
    );
    let implicit = send_json(
        &app,
        Method::PATCH,
        &path,
        session.mutation_headers(),
        Some(&json!({"provider_config":body["provider_config"],"expected_revision":2})),
    )
    .await;
    assert_eq!(implicit.status, StatusCode::CONFLICT);
    let revoked = send(
        &app,
        Method::DELETE,
        &format!("/api/v1/projects/{project}/environment-secret-bindings/{binding}"),
        session.mutation_headers(),
        None,
    )
    .await;
    assert_eq!(revoked.status, StatusCode::NO_CONTENT);
    let disabled = send_json(
        &app,
        Method::PATCH,
        &path,
        session.mutation_headers(),
        Some(&json!({"status":"disabled","expected_revision":2})),
    )
    .await;
    assert_eq!(disabled.status, StatusCode::OK, "{}", disabled.text);
    let denied = send_json(
        &app,
        Method::PATCH,
        &path,
        session.mutation_headers(),
        Some(&json!({"status":"active","expected_revision":3})),
    )
    .await;
    assert_eq!(denied.status, StatusCode::UNPROCESSABLE_ENTITY);
    let manual = send_json(
        &app,
        Method::PATCH,
        &path,
        session.mutation_headers(),
        Some(
            &json!({"provider_config":body["provider_config"],"deploy_policy":"manual","url":null,
            "target_branch":null,"status":"active","expected_revision":3}),
        ),
    )
    .await;
    assert_eq!(manual.status, StatusCode::OK, "{}", manual.text);
    let saved = send(&app, Method::GET, &path, session.read_headers(), None).await;
    assert_eq!(saved.body["deploy_policy"], "manual");
    assert!(saved.body["provider_config"]["observe_push"].is_null());
    assert!(saved.body["url"].is_null() && saved.body["target_branch"].is_null());
    assert_eq!(gitea.request_count(), 0);
}

#[tokio::test]
async fn slow_readiness_releases_project_and_binding_locks_and_honors_inflight_revocation() {
    use std::time::Duration;
    let Some(db) = migrated_test_db_or_skip("push_inflight").await else {
        return;
    };
    let gitea = MockGitea::start().await;
    let app = TestApp::new_with_providers_and_gitea(&db, now(), registry(), gitea_client());
    let (project, owner, session) = setup(&app, &gitea).await;
    configure(&app, &session, project, &gitea).await;
    let worker = worker_http(&app, &app.pool, project, owner).await;
    let task = merge(
        &worker,
        &session,
        project,
        &gitea,
        &"0".repeat(40),
        MERGE_A,
        REMOTE_MERGE_A,
    )
    .await;
    run(&gitea, REMOTE_MERGE_A, 101);
    let pause = Arc::new((Notify::new(), Notify::new()));
    gitea.state.lock().unwrap().push.pause = Some(pause.clone());
    let running = app.state.clone();
    let poll = tokio::spawn(async move { reconcile_once(&running).await.unwrap() });
    tokio::time::timeout(Duration::from_secs(5), pause.0.notified())
        .await
        .unwrap();
    let calls = gitea.request_count();
    let duplicate = tokio::time::timeout(Duration::from_secs(2), reconcile_once(&app.state))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(duplicate.polled_deployments, 0);
    assert_eq!(gitea.request_count(), calls);
    let id:Uuid=sqlx::query_scalar("SELECT id FROM environment_secret_bindings WHERE project_id=$1 AND provider='gitea_actions' AND secret_ref=$2")
        .bind(project).bind(READ_REF).fetch_one(&app.pool).await.unwrap();
    let path = format!("/api/v1/projects/{project}/environment-secret-bindings/{id}");
    let revoked = tokio::time::timeout(
        Duration::from_secs(2),
        send(
            &app,
            Method::DELETE,
            &path,
            session.mutation_headers(),
            None,
        ),
    )
    .await
    .expect("a slow health endpoint blocked revocation");
    assert_eq!(revoked.status, StatusCode::NO_CONTENT);
    let unlocked: Uuid = sqlx::query_scalar(
        "SELECT p.id FROM projects p JOIN environments e ON e.project_id=p.id
        JOIN tasks t ON t.project_id=p.id WHERE p.id=$1 AND t.id=$2 FOR UPDATE OF p,e,t NOWAIT",
    )
    .bind(project)
    .bind(task)
    .fetch_one(&app.pool)
    .await
    .unwrap();
    assert_eq!(unlocked, project);
    pause.1.notify_one();
    let report = poll.await.unwrap();
    assert_eq!(
        (report.confirmed_deployments, report.failed_environments),
        (0, 0)
    );
    assert_eq!(
        gitea.request_count(),
        calls,
        "no more Gitea reads after revocation"
    );
    assert_eq!(gitea.state.lock().unwrap().push.receipts, 1);
    let pending = summary(&app, &session, task).await;
    assert_eq!(pending["push_observations"][0]["reason"], "access_denied");
    assert_eq!(pending["deployed"], false);
    assert_eq!(
        reconcile_once(&app.state)
            .await
            .unwrap()
            .confirmed_deployments,
        0
    );
    assert_eq!(gitea.request_count(), calls);
    bind_reader(&app, &session, project, &gitea.base_url).await;
    assert_eq!(
        reconcile_once(&app.state)
            .await
            .unwrap()
            .confirmed_deployments,
        1
    );
    assert_eq!(summary(&app, &session, task).await["deployed"], true);
}

#[tokio::test]
async fn sustained_provider_failure_backs_off_recovers_and_honors_withdrawn_review() {
    let Some(db) = migrated_test_db_or_skip("push_outage").await else {
        return;
    };
    let gitea = MockGitea::start().await;
    let app = TestApp::new_with_providers_and_gitea(&db, now(), registry(), gitea_client());
    let (project, owner, session) = setup(&app, &gitea).await;
    configure(&app, &session, project, &gitea).await;
    let worker = worker_http(&app, &app.pool, project, owner).await;
    let task = merge(
        &worker,
        &session,
        project,
        &gitea,
        &"0".repeat(40),
        MERGE_A,
        REMOTE_MERGE_A,
    )
    .await;
    run(&gitea, REMOTE_MERGE_A, 101);
    gitea.state.lock().unwrap().push.fault = "unavailable";
    for secs in [0, 15, 30] {
        app.set_now(now() + time::Duration::seconds(secs));
        let report = reconcile_once(&app.state).await.unwrap();
        assert_eq!(
            (report.transient_failures, report.updated_deployments),
            (1, usize::from(secs == 0))
        );
    }
    let calls = gitea.request_count();
    gitea.state.lock().unwrap().push.fault = "";
    app.set_now(now() + time::Duration::seconds(45));
    assert_eq!(
        reconcile_once(&app.state).await.unwrap().polled_deployments,
        0
    );
    assert_eq!(gitea.request_count(), calls);
    app.set_now(now() + time::Duration::seconds(60));
    sqlx::query("UPDATE review_decisions SET policy_snapshot=policy_snapshot- 'independent_review' WHERE task_id=$1")
        .bind(task).execute(&app.pool).await.unwrap();
    assert_eq!(
        reconcile_once(&app.state)
            .await
            .unwrap()
            .confirmed_deployments,
        0
    );
    assert_eq!(
        summary(&app, &session, task).await["push_observations"][0]["reason"],
        "review_evidence_missing"
    );
    assert_eq!(gitea.request_count(), calls);
    sqlx::query("UPDATE review_decisions SET policy_snapshot=policy_snapshot||'{\"independent_review\":true}' WHERE task_id=$1")
        .bind(task).execute(&app.pool).await.unwrap();
    assert_eq!(
        reconcile_once(&app.state)
            .await
            .unwrap()
            .confirmed_deployments,
        1
    );
    let result = summary(&app, &session, task).await;
    assert_eq!(result["deployed"], true);
    let deployment = result["deployments"][0]["deployment_id"].as_str().unwrap();
    sqlx::query("UPDATE environment_deployments SET snapshot=jsonb_set(snapshot,'{run_id}','800') WHERE id=$1")
        .bind(Uuid::parse_str(deployment).unwrap()).execute(&app.pool).await.unwrap();
    assert_eq!(summary(&app, &session, task).await["deployed"], false);
    let count: i32 = sqlx::query_scalar("SELECT attempts_used FROM tasks WHERE id=$1")
        .bind(task)
        .fetch_one(&app.pool)
        .await
        .unwrap();
    assert_eq!(count, 1);
}

async fn pause_at_readiness(
    app: &TestApp,
    gitea: &MockGitea,
) -> (Arc<(Notify, Notify)>, JoinHandle<usize>) {
    let pause = Arc::new((Notify::new(), Notify::new()));
    gitea.state.lock().unwrap().push.pause = Some(pause.clone());
    let running = app.state.clone();
    let poll = tokio::spawn(async move {
        let report = reconcile_once(&running).await.unwrap();
        assert_eq!(report.failed_environments, 0);
        report.confirmed_deployments
    });
    tokio::time::timeout(std::time::Duration::from_secs(5), pause.0.notified())
        .await
        .expect("observer reached readiness");
    (pause, poll)
}

#[tokio::test]
async fn withdrawn_review_or_demoted_evidence_owner_stops_further_http_during_a_poll() {
    let Some(db) = migrated_test_db_or_skip("push_permissions").await else {
        return;
    };
    let gitea = MockGitea::start().await;
    let app = TestApp::new_with_providers_and_gitea(&db, now(), registry(), gitea_client());
    let (project, owner, session) = setup(&app, &gitea).await;
    configure(&app, &session, project, &gitea).await;
    let worker = worker_http(&app, &app.pool, project, owner).await;
    let task = merge(
        &worker,
        &session,
        project,
        &gitea,
        &"0".repeat(40),
        MERGE_A,
        REMOTE_MERGE_A,
    )
    .await;
    run(&gitea, REMOTE_MERGE_A, 101);
    let (pause, poll) = pause_at_readiness(&app, &gitea).await;
    sqlx::query("UPDATE review_decisions SET policy_snapshot=policy_snapshot-'independent_review' WHERE task_id=$1")
        .bind(task).execute(&app.pool).await.unwrap();
    pause.1.notify_one();
    assert_eq!(poll.await.unwrap(), 0);
    assert_eq!(
        gitea.state.lock().unwrap().push.receipts,
        1,
        "review withdrawn before the second receipt"
    );
    assert_eq!(
        summary(&app, &session, task).await["push_observations"][0]["reason"],
        "review_evidence_missing"
    );
    sqlx::query("UPDATE review_decisions SET policy_snapshot=policy_snapshot||'{\"independent_review\":true}' WHERE task_id=$1")
        .bind(task).execute(&app.pool).await.unwrap();
    run(&gitea, REMOTE_MERGE_A, 101);
    let (pause, poll) = pause_at_readiness(&app, &gitea).await;
    sqlx::query("UPDATE accounts SET global_role='admin' WHERE id=$1")
        .bind(owner)
        .execute(&app.pool)
        .await
        .unwrap();
    seed_account(&app.pool, "other@example.test", "owner").await;
    pause.1.notify_one();
    assert_eq!(poll.await.unwrap(), 0);
    assert_eq!(gitea.state.lock().unwrap().push.receipts, 1);
    let other = login(&app, "other@example.test").await;
    let calls = gitea.request_count();
    assert_eq!(
        reconcile_once(&app.state)
            .await
            .unwrap()
            .confirmed_deployments,
        0
    );
    assert_eq!(gitea.request_count(), calls);
    assert_eq!(
        summary(&app, &other, task).await["push_observations"][0]["reason"],
        "access_denied"
    );
    let mut another = config(&gitea.base_url);
    another["slug"] = json!("second-alpha");
    let result = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{project}/environments"),
        other.mutation_headers(),
        Some(&another),
    )
    .await;
    assert_eq!(result.status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(
        result.body["error"]["details"]["issues"][0]["code"],
        "secret_binding_required"
    );
}

#[tokio::test]
async fn replacing_a_grant_or_reenabling_the_environment_requires_a_fresh_poll() {
    let Some(db) = migrated_test_db_or_skip("push_reactivated").await else {
        return;
    };
    let gitea = MockGitea::start().await;
    let app = TestApp::new_with_providers_and_gitea(&db, now(), registry(), gitea_client());
    let (project, owner, session) = setup(&app, &gitea).await;
    let env = configure(&app, &session, project, &gitea).await;
    let worker = worker_http(&app, &app.pool, project, owner).await;
    let task = merge(
        &worker,
        &session,
        project,
        &gitea,
        &"0".repeat(40),
        MERGE_A,
        REMOTE_MERGE_A,
    )
    .await;
    let root = format!("/api/v1/projects/{project}");
    let path = format!("{root}/environments/{env}");
    run(&gitea, REMOTE_MERGE_A, 101);
    let (pause, poll) = pause_at_readiness(&app, &gitea).await;
    let id: Uuid = sqlx::query_scalar("SELECT id FROM environment_secret_bindings WHERE project_id=$1 AND provider='push_evidence'")
        .bind(project).fetch_one(&app.pool).await.unwrap();
    let revoked = send(
        &app,
        Method::DELETE,
        &format!("{root}/environment-secret-bindings/{id}"),
        session.mutation_headers(),
        None,
    )
    .await;
    assert_eq!(revoked.status, StatusCode::NO_CONTENT);
    let replacement = bind_proof(&app, &session, project, &gitea.base_url).await;
    assert_ne!(replacement, id.to_string());
    pause.1.notify_one();
    assert_eq!(poll.await.unwrap(), 0);
    assert_eq!(gitea.state.lock().unwrap().push.receipts, 1);
    assert_eq!(
        summary(&app, &session, task).await["push_observations"][0]["reason"],
        "access_denied"
    );

    run(&gitea, REMOTE_MERGE_A, 101);
    let (pause, poll) = pause_at_readiness(&app, &gitea).await;
    for (revision, status) in [(1, "disabled"), (2, "active")] {
        let changed = send_json(
            &app,
            Method::PATCH,
            &path,
            session.mutation_headers(),
            Some(&json!({"expected_revision":revision,"status":status})),
        )
        .await;
        assert_eq!(changed.status, StatusCode::OK, "{}", changed.text);
        assert_eq!(changed.body["status"], status);
        assert!(changed.body["current_deployment_id"].is_null());
    }
    pause.1.notify_one();
    assert_eq!(poll.await.unwrap(), 0);
    assert_eq!(gitea.state.lock().unwrap().push.receipts, 1);
    assert_eq!(summary(&app, &session, task).await["deployed"], false);
    assert_eq!(
        reconcile_once(&app.state)
            .await
            .unwrap()
            .confirmed_deployments,
        1
    );
    assert_eq!(summary(&app, &session, task).await["deployed"], true);
}

#[tokio::test]
async fn later_verified_tip_overtakes_an_inflight_readiness_even_with_stale_provider_responses() {
    let Some(db) = migrated_test_db_or_skip("push_inflight_newer").await else {
        return;
    };
    let gitea = MockGitea::start().await;
    let app = TestApp::new_with_providers_and_gitea(&db, now(), registry(), gitea_client());
    let (project, owner, session) = setup(&app, &gitea).await;
    configure(&app, &session, project, &gitea).await;
    let worker = worker_http(&app, &app.pool, project, owner).await;
    let first = merge(
        &worker,
        &session,
        project,
        &gitea,
        &"0".repeat(40),
        MERGE_A,
        REMOTE_MERGE_A,
    )
    .await;
    run(&gitea, REMOTE_MERGE_A, 101);
    let (pause, poll) = pause_at_readiness(&app, &gitea).await;
    // The local Git proof has advanced even though the Actions server still
    // returns the same complete, healthy response set for the previous head.
    let second = merge(
        &worker,
        &session,
        project,
        &gitea,
        MERGE_A,
        MERGE_B,
        REMOTE_MERGE_B,
    )
    .await;
    pause.1.notify_one();
    assert_eq!(poll.await.unwrap(), 0);
    assert_eq!(gitea.state.lock().unwrap().push.receipts, 1);
    assert_eq!(summary(&app, &session, first).await["deployed"], false);
    run(&gitea, REMOTE_MERGE_B, 102);
    assert_eq!(
        reconcile_once(&app.state)
            .await
            .unwrap()
            .confirmed_deployments,
        1
    );
    for task in [first, second] {
        assert_eq!(
            summary(&app, &session, task).await["deployments"][0]["commit_sha"],
            REMOTE_MERGE_B
        );
    }
    let count: i64 = sqlx::query_scalar("SELECT count(*) FROM environment_deployments")
        .fetch_one(&app.pool)
        .await
        .unwrap();
    assert_eq!(count, 1);
}

#[tokio::test]
async fn final_write_rechecks_grant_identity_and_review_after_database_waits() {
    let Some(db) = migrated_test_db_or_skip("push_final_grants").await else {
        return;
    };
    let gitea = MockGitea::start().await;
    let app = TestApp::new_with_providers_and_gitea(&db, now(), registry(), gitea_client());
    let (project, owner, session) = setup(&app, &gitea).await;
    configure(&app, &session, project, &gitea).await;
    let worker = worker_http(&app, &app.pool, project, owner).await;
    let task = merge(
        &worker,
        &session,
        project,
        &gitea,
        &"0".repeat(40),
        MERGE_A,
        REMOTE_MERGE_A,
    )
    .await;
    run(&gitea, REMOTE_MERGE_A, 101);
    // Interpose between the provider check and the final observation update.
    // Neither an equivalent new grant nor a withdrawn review may be accepted
    // by a transaction that validated the old rows.
    for sql in [
        "UPDATE environment_secret_bindings SET id=gen_random_uuid()
         WHERE project_id=NEW.project_id AND provider='push_evidence'",
        "UPDATE review_decisions SET policy_snapshot=policy_snapshot-'independent_review'
         WHERE task_id=NEW.task_id",
    ] {
        let trigger = format!(
            "CREATE OR REPLACE FUNCTION change_proof() RETURNS trigger LANGUAGE plpgsql AS $$
                BEGIN {sql}; RETURN NEW; END; $$;
             CREATE OR REPLACE TRIGGER change_at_commit AFTER INSERT ON environment_deployments
             FOR EACH ROW EXECUTE FUNCTION change_proof();"
        );
        sqlx::raw_sql(sqlx::AssertSqlSafe(trigger))
            .execute(&app.pool)
            .await
            .unwrap();
        let sweep = reconcile_once(&app.state).await.unwrap();
        assert_eq!(
            (sweep.confirmed_deployments, sweep.failed_environments),
            (0, 0),
            "{sql}"
        );
        assert_eq!(summary(&app, &session, task).await["deployed"], false);
        let counts: (i64, i64) = sqlx::query_as(
            "SELECT (SELECT count(*) FROM environment_deployments),
            (SELECT count(*) FROM environment_deployment_events WHERE event_type='push_confirmed')",
        )
        .fetch_one(&app.pool)
        .await
        .unwrap();
        assert_eq!(counts, (0, 0));
        sqlx::query("UPDATE environment_push_observations SET poll_until=clock_timestamp()-interval '1 second' WHERE poll_id IS NOT NULL")
            .execute(&app.pool).await.unwrap();
    }
    sqlx::query("DROP TRIGGER change_at_commit ON environment_deployments")
        .execute(&app.pool)
        .await
        .unwrap();
    assert_eq!(
        reconcile_once(&app.state)
            .await
            .unwrap()
            .confirmed_deployments,
        1
    );
    assert_eq!(summary(&app, &session, task).await["deployed"], true);
}

#[tokio::test]
async fn missing_readiness_target_or_late_lease_expiry_keeps_the_last_confirmed_deployment() {
    let Some(db) = migrated_test_db_or_skip("push_final_write").await else {
        return;
    };
    let gitea = MockGitea::start().await;
    let app = TestApp::new_with_providers_and_gitea(&db, now(), registry(), gitea_client());
    let (project, owner, session) = setup(&app, &gitea).await;
    configure(&app, &session, project, &gitea).await;
    let worker = worker_http(&app, &app.pool, project, owner).await;
    let first = merge(
        &worker,
        &session,
        project,
        &gitea,
        &"0".repeat(40),
        MERGE_A,
        REMOTE_MERGE_A,
    )
    .await;
    run(&gitea, REMOTE_MERGE_A, 101);
    gitea.state.lock().unwrap().push.fault = "missing_target";
    assert_eq!(
        reconcile_once(&app.state)
            .await
            .unwrap()
            .confirmed_deployments,
        0
    );
    assert_eq!(
        summary(&app, &session, first).await["push_observations"][0]["reason"],
        "invalid_evidence"
    );
    gitea.state.lock().unwrap().push.fault = "";
    assert_eq!(
        reconcile_once(&app.state)
            .await
            .unwrap()
            .confirmed_deployments,
        1
    );
    let second = merge(
        &worker,
        &session,
        project,
        &gitea,
        MERGE_A,
        MERGE_B,
        REMOTE_MERGE_B,
    )
    .await;
    run(&gitea, REMOTE_MERGE_B, 102);
    // Force the timer to expire after obtaining the row locks but before
    // finalizing the observation, without relying on process scheduling.
    sqlx::raw_sql(
        "CREATE FUNCTION expire_poll() RETURNS trigger LANGUAGE plpgsql AS $$
         BEGIN
           UPDATE environment_push_observations SET poll_until=clock_timestamp()-interval '1 second'
           WHERE environment_id=NEW.environment_id AND poll_id IS NOT NULL;
           RETURN NEW;
         END; $$;
         CREATE TRIGGER expire_at_commit AFTER INSERT ON environment_deployments
         FOR EACH ROW EXECUTE FUNCTION expire_poll();",
    )
    .execute(&app.pool)
    .await
    .unwrap();
    let sweep = reconcile_once(&app.state).await.unwrap();
    assert_eq!(
        (sweep.confirmed_deployments, sweep.failed_environments),
        (0, 0)
    );
    assert_eq!(
        summary(&app, &session, first).await["deployments"][0]["commit_sha"],
        REMOTE_MERGE_A
    );
    assert_eq!(summary(&app, &session, second).await["deployed"], false);
    let counts: (i64, i64) = sqlx::query_as(
        "SELECT (SELECT count(*) FROM environment_deployments),
            (SELECT count(*) FROM environment_deployment_events WHERE event_type='push_confirmed')",
    )
    .fetch_one(&app.pool)
    .await
    .unwrap();
    assert_eq!(counts, (1, 1));
}

#[tokio::test]
async fn expired_observation_can_be_reclaimed_once_and_no_longer_blocks_preview_selection() {
    let Some(db) = migrated_test_db_or_skip("push_expired").await else {
        return;
    };
    let gitea = MockGitea::start().await;
    let app = TestApp::new_with_providers_and_gitea(&db, now(), registry(), gitea_client());
    let (project, owner, session) = setup(&app, &gitea).await;
    configure(&app, &session, project, &gitea).await;
    let worker = worker_http(&app, &app.pool, project, owner).await;
    let first = merge(
        &worker,
        &session,
        project,
        &gitea,
        &"0".repeat(40),
        MERGE_A,
        REMOTE_MERGE_A,
    )
    .await;
    run(&gitea, REMOTE_MERGE_A, 101);
    let (pause, poll) = pause_at_readiness(&app, &gitea).await;
    let expire =
        "UPDATE environment_push_observations SET poll_until=clock_timestamp()-interval '1 second'
                  WHERE poll_id IS NOT NULL";
    assert_eq!(
        sqlx::query(expire)
            .execute(&app.pool)
            .await
            .unwrap()
            .rows_affected(),
        1
    );
    let (a, b) = tokio::join!(reconcile_once(&app.state), reconcile_once(&app.state));
    assert_eq!(
        a.unwrap().confirmed_deployments + b.unwrap().confirmed_deployments,
        1
    );
    pause.1.notify_one();
    assert_eq!(poll.await.unwrap(), 0);
    assert_eq!(gitea.state.lock().unwrap().push.receipts, 3);
    assert_eq!(summary(&app, &session, first).await["deployed"], true);

    let second = merge(
        &worker,
        &session,
        project,
        &gitea,
        MERGE_A,
        MERGE_B,
        REMOTE_MERGE_B,
    )
    .await;
    run(&gitea, REMOTE_MERGE_B, 102);
    let base = format!("/api/v1/projects/{project}");
    let stopped = send_json(
        &app,
        Method::POST,
        &format!("{base}/loop/stop"),
        session.mutation_headers(),
        Some(&json!({})),
    )
    .await;
    assert_eq!(stopped.status, StatusCode::OK, "{}", stopped.text);
    let study = send_json(
        &app,
        Method::POST,
        &format!("{base}/design/studies"),
        session.mutation_headers(),
        Some(&json!({"title":"Header","brief":"Align the roster."})),
    )
    .await;
    assert_eq!(study.status, StatusCode::OK, "{}", study.text);
    let selection = json!({"expected_revision":stopped.body["revision"],
        "only_generation":{"job_id":study.body["generation_job_id"],"study_revision":study.body["revision"]},
        "deadline_at":atrium_contracts::time::Timestamp::from_unix_millis(1_800_000_900_000).unwrap()});
    let (pause, poll) = pause_at_readiness(&app, &gitea).await;
    let path = format!("{base}/loop/resume");
    let denied = send_json(
        &app,
        Method::POST,
        &path,
        session.mutation_headers(),
        Some(&selection),
    )
    .await;
    assert_eq!(denied.status, StatusCode::CONFLICT, "{}", denied.text);
    assert_eq!(
        sqlx::query(expire)
            .execute(&app.pool)
            .await
            .unwrap()
            .rows_affected(),
        1
    );
    let allowed = send_json(
        &app,
        Method::POST,
        &path,
        session.mutation_headers(),
        Some(&selection),
    )
    .await;
    assert_eq!(allowed.status, StatusCode::OK, "{}", allowed.text);
    assert_eq!(
        allowed.body["only_generation_job_id"],
        study.body["generation_job_id"]
    );
    pause.1.notify_one();
    assert_eq!(poll.await.unwrap(), 0);
    assert_eq!(
        reconcile_once(&app.state).await.unwrap().polled_deployments,
        0
    );
    assert_eq!(gitea.state.lock().unwrap().push.receipts, 1);
    assert_eq!(summary(&app, &session, second).await["deployed"], false);
    assert_eq!(summary(&app, &session, first).await["deployed"], true);
}
