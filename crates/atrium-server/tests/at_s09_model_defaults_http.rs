//! AT-S09 instance-wide default role models HTTP/PostgreSQL and migration tests:
//! built-in values for all four roles persisted across a server restart, strict model/variant
//! validation and credential rejection, optimistic-concurrency conflicts, transactional audit,
//! global-admin-only mutations (member and project manager denied), PAT scope/read-only denial
//! and migration preservation of explicit per-project model exceptions.

#![allow(clippy::too_many_lines, clippy::similar_names)]

#[path = "p7_03_support/mod.rs"]
mod p7_03_support;
#[path = "support/mod.rs"]
mod support;

use atrium_contracts::ids::WorkerId;
use atrium_contracts::model_defaults::{
    MODEL_DEFAULT_ROLE_KEYS, MODEL_DEFAULTS_SCHEMA_VERSION, RoleModelDefault, RoleModelDefaults,
};
use atrium_contracts::validation::Validate;
use atrium_contracts::worker::{
    ClaimRequest, ClaimResponse, CommandKind, CommandPayload, RunTaskPayload,
};
use atrium_server::db::migrations;
use atrium_server::queue::{CreateTaskInput, QueueActor, QueueService, QueueTaskRequest};
use axum::http::{HeaderMap, HeaderName, HeaderValue, Method, StatusCode, header};
use p7_03_support::{
    TestApp, add_membership, bearer_headers, create_agent_token, create_pat, login, seed_account,
    seed_project, seed_worker, send, send_json,
};
use serde_json::{Value, json};
use sqlx::PgPool;
use time::OffsetDateTime;
use uuid::Uuid;

use support::db::{empty_test_db_or_skip, migrated_test_db_or_skip};

const ENDPOINT: &str = "/api/v1/settings/model-defaults";

fn dt(value: &str) -> OffsetDateTime {
    let ts = atrium_contracts::time::Timestamp::parse(value).expect("parse timestamp");
    OffsetDateTime::from_unix_timestamp_nanos(i128::from(ts.unix_millis()) * 1_000_000)
        .expect("convert timestamp")
}

fn default_roles_body() -> Value {
    json!({
        "roles": {
            "orchestrator": {"model": "openai/gpt-6.3-astra", "variant": "high"},
            "reviewer": {"model": "openai/gpt-6.3-astra", "variant": "high"},
            "programmer": {"model": "deepseek/deepseek-flash", "variant": null},
            "qa": {"model": "deepseek/deepseek-flash", "variant": null}
        }
    })
}

fn assert_roles(body: &Value) {
    let roles = &body["roles"];
    assert_eq!(roles["orchestrator"]["model"], "openai/gpt-6.3-astra");
    assert_eq!(roles["orchestrator"]["variant"], "high");
    assert_eq!(roles["reviewer"]["model"], "openai/gpt-6.3-astra");
    assert_eq!(roles["reviewer"]["variant"], "high");
    assert_eq!(roles["programmer"]["model"], "deepseek/deepseek-flash");
    assert_eq!(roles["programmer"]["variant"], Value::Null);
    assert_eq!(roles["qa"]["model"], "deepseek/deepseek-flash");
    assert_eq!(roles["qa"]["variant"], Value::Null);
}

async fn stored_role_defaults(pool: &PgPool) -> Vec<(String, String, Option<String>)> {
    sqlx::query_as(
        "SELECT role_key, model, variant FROM instance_role_model_defaults ORDER BY role_key",
    )
    .fetch_all(pool)
    .await
    .expect("query instance role model defaults")
}

type AuditRow = (String, Option<Uuid>, Option<Uuid>, Option<String>, Value);
type RawAuditRow = (
    String,
    Option<Uuid>,
    Option<Uuid>,
    Option<String>,
    sqlx::types::Json<Value>,
);

async fn audit_rows(pool: &PgPool, action: &str) -> Vec<AuditRow> {
    let rows: Vec<RawAuditRow> = sqlx::query_as(
        "SELECT action, actor_account_id, target_id, target_type, metadata FROM audit_events \
         WHERE action = $1 ORDER BY seq ASC",
    )
    .bind(action)
    .fetch_all(pool)
    .await
    .expect("query audit rows");
    rows.into_iter()
        .map(|(action, actor, target, target_type, metadata)| {
            (action, actor, target, target_type, metadata.0)
        })
        .collect()
}

#[allow(clippy::too_many_arguments)]
async fn assert_model_defaults_state_unchanged(
    app: &TestApp,
    session: &p7_03_support::Session,
    expected_revision: u64,
    expected_roles: &Value,
    expected_updated_at: &Value,
    expected_stored: &[(String, String, Option<String>)],
    expected_audits: &[AuditRow],
) {
    let read = send(app, Method::GET, ENDPOINT, session.read_headers(), None).await;
    assert_eq!(read.status, StatusCode::OK, "{}", read.text);
    let expected_etag = format!("W/\"{expected_revision}\"");
    assert_eq!(read.header("etag"), Some(expected_etag.as_str()));
    assert_eq!(read.body["revision"], expected_revision);
    assert_eq!(&read.body["roles"], expected_roles);
    assert_eq!(&read.body["updated_at"], expected_updated_at);
    assert_eq!(&stored_role_defaults(&app.pool).await, expected_stored);
    let direct_revision: i64 =
        sqlx::query_scalar("SELECT revision FROM instance_settings WHERE id = $1")
            .bind(Uuid::from_u128(1))
            .fetch_one(&app.pool)
            .await
            .expect("read instance settings revision");
    assert_eq!(
        direct_revision,
        i64::try_from(expected_revision).expect("revision")
    );
    let audits = audit_rows(&app.pool, "instance.model_defaults.updated").await;
    assert_eq!(&audits, expected_audits);
}

#[tokio::test]
async fn model_defaults_persist_across_restart_and_restrict_mutations_to_global_admins() {
    let Some(db) = migrated_test_db_or_skip("ats09_defaults_restart_auth").await else {
        return;
    };
    let now = dt("2026-09-01T10:00:00.000Z");
    let app = TestApp::new(&db, now);
    let owner = seed_account(&app.pool, "ats09-owner@example.test", "owner").await;
    let admin_id = seed_account(&app.pool, "ats09-admin@example.test", "admin").await;
    let member = seed_account(&app.pool, "ats09-member@example.test", "member").await;
    let manager = seed_account(&app.pool, "ats09-manager@example.test", "member").await;
    let project = seed_project(&app.pool, "ats09-project", "AT-S09 Project", owner).await;
    add_membership(&app.pool, project, member, "member", owner).await;
    add_membership(&app.pool, project, manager, "manager", owner).await;

    let owner_session = login(&app, "ats09-owner@example.test").await;
    let member_session = login(&app, "ats09-member@example.test").await;
    let manager_session = login(&app, "ats09-manager@example.test").await;

    // Unauthenticated reads are rejected.
    let unauth = send(&app, Method::GET, ENDPOINT, HeaderMap::new(), None).await;
    unauth.assert_error(StatusCode::UNAUTHORIZED, "auth_required");

    // Initial GET exposes all four built-in role defaults, revision 1 and weak ETag.
    let initial = send(
        &app,
        Method::GET,
        ENDPOINT,
        owner_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(initial.status, StatusCode::OK, "{}", initial.text);
    assert_eq!(initial.header("etag"), Some("W/\"1\""));
    assert_eq!(
        initial.body["schema_version"],
        MODEL_DEFAULTS_SCHEMA_VERSION
    );
    assert_eq!(initial.body["revision"], 1);
    assert!(initial.body["updated_at"].as_str().is_some());
    assert_roles(&initial.body);
    let role_keys: std::collections::BTreeSet<&str> = initial.body["roles"]
        .as_object()
        .expect("roles object")
        .keys()
        .map(String::as_str)
        .collect();
    assert_eq!(role_keys, MODEL_DEFAULT_ROLE_KEYS.into_iter().collect());
    let persisted = stored_role_defaults(&app.pool).await;
    assert_eq!(
        persisted,
        vec![
            (
                "orchestrator".to_owned(),
                "openai/gpt-6.3-astra".to_owned(),
                Some("high".to_owned())
            ),
            (
                "programmer".to_owned(),
                "deepseek/deepseek-flash".to_owned(),
                None
            ),
            ("qa".to_owned(), "deepseek/deepseek-flash".to_owned(), None),
            (
                "reviewer".to_owned(),
                "openai/gpt-6.3-astra".to_owned(),
                Some("high".to_owned())
            ),
        ]
    );

    // Ordinary member and project manager without global rights may read but never mutate.
    for session in [&member_session, &manager_session] {
        let read = send(&app, Method::GET, ENDPOINT, session.read_headers(), None).await;
        assert_eq!(read.status, StatusCode::OK, "{}", read.text);
        assert_roles(&read.body);

        let mut put_body = default_roles_body();
        put_body["expected_revision"] = json!(1);
        put_body["roles"]["orchestrator"]["model"] = json!("attacker/model");
        let put = send_json(
            &app,
            Method::PUT,
            ENDPOINT,
            session.mutation_headers(),
            Some(&put_body),
        )
        .await;
        put.assert_error(StatusCode::FORBIDDEN, "forbidden");

        let patch_body = json!({
            "expected_revision": 1,
            "roles": {"programmer": {"model": "attacker/model"}}
        });
        let patch = send_json(
            &app,
            Method::PATCH,
            ENDPOINT,
            session.mutation_headers(),
            Some(&patch_body),
        )
        .await;
        patch.assert_error(StatusCode::FORBIDDEN, "forbidden");
    }
    assert_eq!(
        audit_rows(&app.pool, "instance.model_defaults.updated")
            .await
            .len(),
        0
    );
    assert_eq!(
        stored_role_defaults(&app.pool).await[0].1,
        "openai/gpt-6.3-astra"
    );

    // Cookie mutation without CSRF is rejected before any persisted change.
    let mut no_csrf = owner_session.read_headers();
    no_csrf.insert(
        header::CONTENT_TYPE,
        "application/json".parse().expect("content type"),
    );
    let csrf_denied = send_json(
        &app,
        Method::PUT,
        ENDPOINT,
        no_csrf,
        Some(&default_roles_body()),
    )
    .await;
    csrf_denied.assert_error(StatusCode::FORBIDDEN, "csrf_failed");

    // Owner full replacement with expected_revision succeeds and persists model + variant.
    let updated_roles = json!({
        "orchestrator": {"model": "openai/gpt-6.3-astra", "variant": "max"},
        "reviewer": {"model": "openai/gpt-6.3-astra", "variant": "medium"},
        "programmer": {"model": "deepseek/deepseek-v4", "variant": "high"},
        "qa": {"model": "deepseek/deepseek-flash", "variant": "low"}
    });
    let put_body = json!({
        "expected_revision": 1,
        "roles": updated_roles
    });
    let updated = send_json(
        &app,
        Method::PUT,
        ENDPOINT,
        owner_session.mutation_headers(),
        Some(&put_body),
    )
    .await;
    assert_eq!(updated.status, StatusCode::OK, "{}", updated.text);
    assert_eq!(updated.header("etag"), Some("W/\"2\""));
    assert_eq!(updated.body["revision"], 2);
    assert_eq!(updated.body["roles"], updated_roles);

    let persisted = stored_role_defaults(&app.pool).await;
    let orchestrator = persisted
        .iter()
        .find(|(key, _, _)| key == "orchestrator")
        .expect("orchestrator row");
    assert_eq!(orchestrator.1, "openai/gpt-6.3-astra");
    assert_eq!(orchestrator.2.as_deref(), Some("max"));
    let programmer = persisted
        .iter()
        .find(|(key, _, _)| key == "programmer")
        .expect("programmer row");
    assert_eq!(programmer.1, "deepseek/deepseek-v4");
    assert_eq!(programmer.2.as_deref(), Some("high"));

    // Audit was recorded atomically with the update and stores no credentials.
    let audits = audit_rows(&app.pool, "instance.model_defaults.updated").await;
    assert_eq!(audits.len(), 1);
    let (action, actor, target_id, target_type, metadata) = &audits[0];
    assert_eq!(action, "instance.model_defaults.updated");
    assert_eq!(*actor, Some(owner));
    assert_eq!(*target_type, Some("instance_settings".to_owned()));
    assert!(target_id.is_some());
    assert_eq!(metadata["revision"], 2);
    assert_eq!(metadata["roles"], updated_roles);
    assert!(!metadata.to_string().to_lowercase().contains("api_key"));
    assert!(!metadata.to_string().to_lowercase().contains("credential"));

    // Simulate a server restart: a fresh AppState/router reads the same persisted values.
    drop(app);
    let restarted = TestApp::new(&db, dt("2026-09-01T11:00:00.000Z"));
    let restarted_owner = login(&restarted, "ats09-owner@example.test").await;
    let after_restart = send(
        &restarted,
        Method::GET,
        ENDPOINT,
        restarted_owner.read_headers(),
        None,
    )
    .await;
    assert_eq!(
        after_restart.status,
        StatusCode::OK,
        "{}",
        after_restart.text
    );
    assert_eq!(after_restart.header("etag"), Some("W/\"2\""));
    assert_eq!(after_restart.body["revision"], 2);
    assert_eq!(after_restart.body["roles"], updated_roles);

    // PATCH updates only the selected role/variant, keeps others and bumps the revision.
    let patch_body = json!({
        "expected_revision": 2,
        "roles": {
            "qa": {"variant": null},
            "orchestrator": {"variant": "high"}
        }
    });
    let patched = send_json(
        &restarted,
        Method::PATCH,
        ENDPOINT,
        restarted_owner.mutation_headers(),
        Some(&patch_body),
    )
    .await;
    assert_eq!(patched.status, StatusCode::OK, "{}", patched.text);
    assert_eq!(patched.header("etag"), Some("W/\"3\""));
    assert_eq!(patched.body["revision"], 3);
    assert_eq!(patched.body["roles"]["orchestrator"]["variant"], "high");
    assert_eq!(patched.body["roles"]["qa"]["variant"], Value::Null);
    assert_eq!(
        patched.body["roles"]["qa"]["model"],
        "deepseek/deepseek-flash"
    );
    assert_eq!(
        patched.body["roles"]["programmer"]["model"],
        "deepseek/deepseek-v4"
    );

    // Admin (global) can also update; read-only PAT and PAT without ops:admin are denied.
    let admin_session = login(&restarted, "ats09-admin@example.test").await;
    let admin_patch = json!({
        "expected_revision": 3,
        "roles": {"reviewer": {"model": "openai/gpt-6.3-astra", "variant": "high"}}
    });
    let admin_updated = send_json(
        &restarted,
        Method::PATCH,
        ENDPOINT,
        admin_session.mutation_headers(),
        Some(&admin_patch),
    )
    .await;
    assert_eq!(
        admin_updated.status,
        StatusCode::OK,
        "{}",
        admin_updated.text
    );
    assert_eq!(admin_updated.body["revision"], 4);

    let (admin_pat, _) = create_pat(
        &restarted.pool,
        admin_id,
        &[],
        &["project:read"],
        false,
        "no-admin",
    )
    .await;
    let pat_denied = send_json(
        &restarted,
        Method::PUT,
        ENDPOINT,
        bearer_headers(&admin_pat),
        Some(&json!({
            "expected_revision": 4,
            "roles": updated_roles
        })),
    )
    .await;
    pat_denied.assert_error(StatusCode::FORBIDDEN, "insufficient_scope");

    let (read_only_pat, _) = create_pat(
        &restarted.pool,
        admin_id,
        &[],
        &["ops:admin"],
        true,
        "ro-admin",
    )
    .await;
    let read_only_denied = send_json(
        &restarted,
        Method::PUT,
        ENDPOINT,
        bearer_headers(&read_only_pat),
        Some(&json!({
            "expected_revision": 4,
            "roles": updated_roles
        })),
    )
    .await;
    read_only_denied.assert_error(StatusCode::FORBIDDEN, "insufficient_scope");

    let (writable_pat, _) = create_pat(
        &restarted.pool,
        admin_id,
        &[],
        &["ops:admin"],
        false,
        "rw-admin",
    )
    .await;
    let pat_updated = send_json(
        &restarted,
        Method::PUT,
        ENDPOINT,
        bearer_headers(&writable_pat),
        Some(&json!({
            "expected_revision": 4,
            "roles": default_roles_body()["roles"]
        })),
    )
    .await;
    assert_eq!(pat_updated.status, StatusCode::OK, "{}", pat_updated.text);
    assert_eq!(pat_updated.body["revision"], 5);
    assert_roles(&pat_updated.body);

    let (agent_token, _) =
        create_agent_token(&restarted.pool, owner, &[project], &["worker:claim"], None).await;
    let agent_denied = send(
        &restarted,
        Method::GET,
        ENDPOINT,
        bearer_headers(&agent_token),
        None,
    )
    .await;
    agent_denied.assert_error(StatusCode::FORBIDDEN, "insufficient_scope");
}

#[tokio::test]
async fn model_defaults_validate_models_variants_and_reject_stored_credentials() {
    let Some(db) = migrated_test_db_or_skip("ats09_defaults_validation").await else {
        return;
    };
    let app = TestApp::new(&db, dt("2026-09-02T10:00:00.000Z"));
    let _owner = seed_account(&app.pool, "ats09-val-owner@example.test", "owner").await;
    let session = login(&app, "ats09-val-owner@example.test").await;
    let secret = "sk-1234567890abcdefghijklmnopqrstuv";
    let api_key = "TEST_ATS09_API_KEY_never_persist";

    let mut invalid_bodies: Vec<(Value, &str, &str)> = Vec::new();
    let mut missing_provider = default_roles_body();
    missing_provider["roles"]["orchestrator"]["model"] = json!("gpt-without-provider");
    invalid_bodies.push((
        missing_provider,
        "/roles/orchestrator/model",
        "invalid_format",
    ));

    let mut suffix_in_model = default_roles_body();
    suffix_in_model["roles"]["reviewer"]["model"] = json!("openai/gpt-6.3-astra#high");
    invalid_bodies.push((suffix_in_model, "/roles/reviewer/model", "invalid_format"));

    let mut empty_model = default_roles_body();
    empty_model["roles"]["programmer"]["model"] = json!("");
    invalid_bodies.push((empty_model, "/roles/programmer/model", "required"));

    let mut long_model = default_roles_body();
    long_model["roles"]["qa"]["model"] = json!(format!("openai/{}", "a".repeat(260)));
    invalid_bodies.push((long_model, "/roles/qa/model", "too_long"));

    let mut secret_model = default_roles_body();
    secret_model["roles"]["qa"]["model"] = json!(secret);
    invalid_bodies.push((secret_model, "/roles/qa/model", "secret_detected"));

    let mut empty_variant = default_roles_body();
    empty_variant["roles"]["orchestrator"]["variant"] = json!("");
    invalid_bodies.push((
        empty_variant,
        "/roles/orchestrator/variant",
        "invalid_format",
    ));

    let mut bad_variant = default_roles_body();
    bad_variant["roles"]["reviewer"]["variant"] = json!("high mode");
    invalid_bodies.push((bad_variant, "/roles/reviewer/variant", "invalid_format"));

    let mut long_variant = default_roles_body();
    long_variant["roles"]["programmer"]["variant"] = json!("v".repeat(80));
    invalid_bodies.push((long_variant, "/roles/programmer/variant", "too_long"));

    let mut secret_variant = default_roles_body();
    secret_variant["roles"]["qa"]["variant"] = json!("sk-1234567890abcdefghijklmnopqrstuv");
    invalid_bodies.push((secret_variant, "/roles/qa/variant", "secret_detected"));

    for (body, path, code) in invalid_bodies {
        let response = send_json(
            &app,
            Method::PUT,
            ENDPOINT,
            session.mutation_headers(),
            Some(&body),
        )
        .await;
        response.assert_error(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
        assert!(
            !response.text.contains(secret) && !response.text.contains(api_key),
            "error response must not echo secret input: {}",
            response.text
        );
        let issues = response.body["error"]["details"]["issues"]
            .as_array()
            .expect("validation issues");
        assert!(
            issues
                .iter()
                .any(|issue| issue["path"] == path && issue["code"] == code),
            "expected issue {path} {code}, got {issues:?} in {}",
            response.text
        );
    }

    // Unknown roles (for example `designer`) and credential-like fields are strict schema errors.
    let mut unknown_role = default_roles_body();
    unknown_role["roles"]["designer"] = json!({"model": "openai/gpt-5", "variant": null});
    let response = send_json(
        &app,
        Method::PUT,
        ENDPOINT,
        session.mutation_headers(),
        Some(&unknown_role),
    )
    .await;
    response.assert_error(StatusCode::BAD_REQUEST, "malformed_request");

    let mut credential_field = default_roles_body();
    credential_field["api_key"] = json!(api_key);
    let response = send_json(
        &app,
        Method::PUT,
        ENDPOINT,
        session.mutation_headers(),
        Some(&credential_field),
    )
    .await;
    response.assert_error(StatusCode::BAD_REQUEST, "malformed_request");
    assert!(!response.text.contains(api_key));

    let mut nested_credential = default_roles_body();
    nested_credential["roles"]["orchestrator"]["api_key"] = json!(api_key);
    let response = send_json(
        &app,
        Method::PUT,
        ENDPOINT,
        session.mutation_headers(),
        Some(&nested_credential),
    )
    .await;
    response.assert_error(StatusCode::BAD_REQUEST, "malformed_request");

    // Invalid PATCH variants and empty patches are rejected too.
    let response = send_json(
        &app,
        Method::PATCH,
        ENDPOINT,
        session.mutation_headers(),
        Some(&json!({"roles": {}})),
    )
    .await;
    response.assert_error(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");

    let response = send_json(
        &app,
        Method::PATCH,
        ENDPOINT,
        session.mutation_headers(),
        Some(&json!({
            "roles": {"programmer": {"model": "deepseek/deepseek-flash", "variant": "bad#variant"}}
        })),
    )
    .await;
    response.assert_error(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");

    // Nothing was persisted or audited, and the schema has no credential columns.
    let unchanged = send(&app, Method::GET, ENDPOINT, session.read_headers(), None).await;
    assert_eq!(unchanged.status, StatusCode::OK);
    assert_eq!(unchanged.body["revision"], 1);
    assert_roles(&unchanged.body);
    assert_eq!(
        audit_rows(&app.pool, "instance.model_defaults.updated")
            .await
            .len(),
        0
    );
    let columns: Vec<String> = sqlx::query_scalar(
        "SELECT column_name::text FROM information_schema.columns \
         WHERE table_schema = 'public' AND table_name = 'instance_role_model_defaults' \
         ORDER BY ordinal_position",
    )
    .fetch_all(&app.pool)
    .await
    .expect("columns");
    assert_eq!(columns, vec!["role_key", "model", "variant", "updated_at"]);
    let settings_columns: Vec<String> = sqlx::query_scalar(
        "SELECT column_name::text FROM information_schema.columns \
         WHERE table_schema = 'public' AND table_name = 'instance_settings' \
         ORDER BY ordinal_position",
    )
    .fetch_all(&app.pool)
    .await
    .expect("settings columns");
    assert_eq!(settings_columns, vec!["id", "revision", "updated_at"]);
}

#[tokio::test]
async fn model_defaults_reject_credential_bearing_references_on_put_and_patch_without_side_effects()
{
    let Some(db) = migrated_test_db_or_skip("ats09_defaults_credentials").await else {
        return;
    };
    let app = TestApp::new(&db, dt("2026-09-04T10:00:00.000Z"));
    let _owner = seed_account(&app.pool, "ats09-cred-owner@example.test", "owner").await;
    let session = login(&app, "ats09-cred-owner@example.test").await;

    // Start from a non-default persisted baseline (revision 2 + one audit row) so regressions must
    // prove rejected credential-bearing references leave existing values, revision and audit intact.
    let baseline_roles = json!({
        "orchestrator": {"model": "openai/gpt-6.3-astra", "variant": "max"},
        "reviewer": {"model": "openai/gpt-next", "variant": null},
        "programmer": {"model": "deepseek/deepseek-v4", "variant": "low"},
        "qa": {"model": "deepseek/deepseek-pro", "variant": "medium"}
    });
    let baseline = send_json(
        &app,
        Method::PUT,
        ENDPOINT,
        session.mutation_headers(),
        Some(&json!({"expected_revision": 1, "roles": baseline_roles})),
    )
    .await;
    assert_eq!(baseline.status, StatusCode::OK, "{}", baseline.text);
    assert_eq!(baseline.body["revision"], 2);
    assert_eq!(baseline.body["roles"], baseline_roles);

    let stored_before = stored_role_defaults(&app.pool).await;
    let audits_before = audit_rows(&app.pool, "instance.model_defaults.updated").await;
    assert_eq!(audits_before.len(), 1);
    let view_before = send(&app, Method::GET, ENDPOINT, session.read_headers(), None).await;
    assert_eq!(view_before.status, StatusCode::OK, "{}", view_before.text);
    let updated_at_before = view_before.body["updated_at"].clone();

    let credential = "TEST_ATS09_CREDENTIAL_hunter2";
    let sk_secret = "sk-1234567890abcdefghijklmnopqrstuv";
    let model_cases = [
        (
            format!("https://alice:{credential}@models.example.test/openai/gpt-6.3-astra"),
            "secret_detected",
        ),
        (
            format!("alice:{credential}@models.example.test/openai"),
            "secret_detected",
        ),
        (
            format!("openai/gpt-6.3-astra?api_key={credential}"),
            "secret_detected",
        ),
        (
            format!("openai/gpt-6.3-astra?key={credential}"),
            "secret_detected",
        ),
        (format!("openai/{sk_secret}"), "secret_detected"),
        (
            format!("openai/gpt-6.3-astra%3Fapi_key%3D{credential}"),
            "secret_detected",
        ),
        ("openai/gpt-6.3-astra#high".to_owned(), "invalid_format"),
    ];
    for (attack, expected_code) in &model_cases {
        let mut put_body = json!({"expected_revision": 2, "roles": baseline_roles});
        put_body["roles"]["qa"]["model"] = json!(attack);
        let put = send_json(
            &app,
            Method::PUT,
            ENDPOINT,
            session.mutation_headers(),
            Some(&put_body),
        )
        .await;
        put.assert_error(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
        assert!(
            !put.text.contains(credential) && !put.text.contains(sk_secret),
            "PUT validation error must not echo credential input: {}",
            put.text
        );
        assert!(
            put.body["error"]["details"]["issues"]
                .as_array()
                .expect("issues")
                .iter()
                .any(|issue| issue["path"] == "/roles/qa/model" && issue["code"] == *expected_code),
            "PUT expected /roles/qa/model {expected_code} for {attack}, got {}",
            put.text
        );
        assert_model_defaults_state_unchanged(
            &app,
            &session,
            2,
            &baseline_roles,
            &updated_at_before,
            &stored_before,
            &audits_before,
        )
        .await;

        let patch = send_json(
            &app,
            Method::PATCH,
            ENDPOINT,
            session.mutation_headers(),
            Some(&json!({
                "expected_revision": 2,
                "roles": {"qa": {"model": attack}}
            })),
        )
        .await;
        patch.assert_error(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
        assert!(
            !patch.text.contains(credential) && !patch.text.contains(sk_secret),
            "PATCH validation error must not echo credential input: {}",
            patch.text
        );
        assert!(
            patch.body["error"]["details"]["issues"]
                .as_array()
                .expect("issues")
                .iter()
                .any(|issue| issue["path"] == "/roles/qa/model" && issue["code"] == *expected_code),
            "PATCH expected /roles/qa/model {expected_code} for {attack}, got {}",
            patch.text
        );
        assert_model_defaults_state_unchanged(
            &app,
            &session,
            2,
            &baseline_roles,
            &updated_at_before,
            &stored_before,
            &audits_before,
        )
        .await;
    }

    // Credential-bearing variants are rejected on both PUT and PATCH too.
    let mut put_variant = json!({"expected_revision": 2, "roles": baseline_roles});
    put_variant["roles"]["qa"]["variant"] = json!(sk_secret);
    let put_variant_response = send_json(
        &app,
        Method::PUT,
        ENDPOINT,
        session.mutation_headers(),
        Some(&put_variant),
    )
    .await;
    put_variant_response.assert_error(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
    assert!(!put_variant_response.text.contains(sk_secret));
    assert!(
        put_variant_response.body["error"]["details"]["issues"]
            .as_array()
            .expect("issues")
            .iter()
            .any(|issue| issue["path"] == "/roles/qa/variant"
                && issue["code"] == "secret_detected"),
        "{}",
        put_variant_response.text
    );
    assert_model_defaults_state_unchanged(
        &app,
        &session,
        2,
        &baseline_roles,
        &updated_at_before,
        &stored_before,
        &audits_before,
    )
    .await;

    let patch_variant_response = send_json(
        &app,
        Method::PATCH,
        ENDPOINT,
        session.mutation_headers(),
        Some(&json!({
            "expected_revision": 2,
            "roles": {"qa": {"variant": sk_secret}}
        })),
    )
    .await;
    patch_variant_response.assert_error(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
    assert!(!patch_variant_response.text.contains(sk_secret));
    assert!(
        patch_variant_response.body["error"]["details"]["issues"]
            .as_array()
            .expect("issues")
            .iter()
            .any(|issue| issue["path"] == "/roles/qa/variant"
                && issue["code"] == "secret_detected"),
        "{}",
        patch_variant_response.text
    );
    assert_model_defaults_state_unchanged(
        &app,
        &session,
        2,
        &baseline_roles,
        &updated_at_before,
        &stored_before,
        &audits_before,
    )
    .await;
}

#[tokio::test]
async fn model_defaults_enforce_revision_conflicts_and_serialize_concurrent_writes() {
    let Some(db) = migrated_test_db_or_skip("ats09_defaults_concurrency").await else {
        return;
    };
    let app = TestApp::new(&db, dt("2026-09-03T10:00:00.000Z"));
    let _owner = seed_account(&app.pool, "ats09-race-owner@example.test", "owner").await;
    let session = login(&app, "ats09-race-owner@example.test").await;

    let first_roles = json!({
        "orchestrator": {"model": "openai/gpt-6.3-astra", "variant": "high"},
        "reviewer": {"model": "openai/gpt-6.3-astra", "variant": "high"},
        "programmer": {"model": "deepseek/deepseek-v4", "variant": null},
        "qa": {"model": "deepseek/deepseek-flash", "variant": null}
    });
    let first = send_json(
        &app,
        Method::PUT,
        ENDPOINT,
        session.mutation_headers(),
        Some(&json!({"expected_revision": 1, "roles": first_roles})),
    )
    .await;
    assert_eq!(first.status, StatusCode::OK, "{}", first.text);
    assert_eq!(first.body["revision"], 2);

    // A revision precondition is mandatory for both PUT and PATCH; neither body nor header means
    // the write is rejected without touching state or audit.
    let missing_put = send_json(
        &app,
        Method::PUT,
        ENDPOINT,
        session.mutation_headers(),
        Some(&json!({"roles": default_roles_body()["roles"]})),
    )
    .await;
    missing_put.assert_error(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
    assert!(
        missing_put.body["error"]["details"]["issues"]
            .as_array()
            .expect("issues")
            .iter()
            .any(|issue| issue["path"] == "/expected_revision" && issue["code"] == "required"),
        "{}",
        missing_put.text
    );
    let missing_patch = send_json(
        &app,
        Method::PATCH,
        ENDPOINT,
        session.mutation_headers(),
        Some(&json!({"roles": {"programmer": {"model": "deepseek/deepseek-v4"}}})),
    )
    .await;
    missing_patch.assert_error(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
    let star_if_match = send_json(
        &app,
        Method::PATCH,
        ENDPOINT,
        {
            let mut headers = session.mutation_headers();
            headers.insert(header::IF_MATCH, "*".parse().expect("if-match"));
            headers
        },
        Some(&json!({"roles": {"programmer": {"model": "deepseek/deepseek-v4"}}})),
    )
    .await;
    star_if_match.assert_error(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
    let unchanged_after_missing_precondition =
        send(&app, Method::GET, ENDPOINT, session.read_headers(), None).await;
    assert_eq!(unchanged_after_missing_precondition.body["revision"], 2);
    assert_eq!(
        audit_rows(&app.pool, "instance.model_defaults.updated")
            .await
            .len(),
        1
    );

    // Stale expected_revision conflicts with current revision and leaves state untouched.
    let stale_body = json!({
        "expected_revision": 1,
        "roles": default_roles_body()["roles"]
    });
    let stale = send_json(
        &app,
        Method::PUT,
        ENDPOINT,
        session.mutation_headers(),
        Some(&stale_body),
    )
    .await;
    stale.assert_error(StatusCode::CONFLICT, "revision_conflict");
    assert_eq!(stale.body["error"]["details"]["revision"], 2);

    // Stale If-Match conflicts likewise.
    let mut stale_headers = session.mutation_headers();
    stale_headers.insert(header::IF_MATCH, "W/\"1\"".parse().expect("if-match"));
    let stale_if_match = send_json(
        &app,
        Method::PUT,
        ENDPOINT,
        stale_headers,
        Some(&json!({"roles": default_roles_body()["roles"]})),
    )
    .await;
    stale_if_match.assert_error(StatusCode::CONFLICT, "revision_conflict");
    assert_eq!(stale_if_match.body["error"]["details"]["revision"], 2);

    // Current If-Match succeeds.
    let mut current_headers = session.mutation_headers();
    current_headers.insert(header::IF_MATCH, "W/\"2\"".parse().expect("if-match"));
    let current = send_json(
        &app,
        Method::PATCH,
        ENDPOINT,
        current_headers,
        Some(&json!({
            "roles": {"programmer": {"variant": "max"}}
        })),
    )
    .await;
    assert_eq!(current.status, StatusCode::OK, "{}", current.text);
    assert_eq!(current.body["revision"], 3);

    // Two concurrent writers using the same expected revision: exactly one wins under the row
    // lock, the other gets revision_conflict with the winner's revision.
    let body_a = json!({
        "expected_revision": 3,
        "roles": {
            "orchestrator": {"model": "openai/gpt-6.3-astra", "variant": "a"},
            "reviewer": {"model": "openai/gpt-6.3-astra", "variant": "a"},
            "programmer": {"model": "deepseek/deepseek-v4", "variant": "a"},
            "qa": {"model": "deepseek/deepseek-flash", "variant": "a"}
        }
    });
    let body_b = json!({
        "expected_revision": 3,
        "roles": {
            "orchestrator": {"model": "openai/gpt-6.3-astra", "variant": "b"},
            "reviewer": {"model": "openai/gpt-6.3-astra", "variant": "b"},
            "programmer": {"model": "deepseek/deepseek-v4", "variant": "b"},
            "qa": {"model": "deepseek/deepseek-flash", "variant": "b"}
        }
    });
    let headers_a = session.mutation_headers();
    let headers_b = session.mutation_headers();
    let (response_a, response_b) = tokio::join!(
        send_json(&app, Method::PUT, ENDPOINT, headers_a, Some(&body_a)),
        send_json(&app, Method::PUT, ENDPOINT, headers_b, Some(&body_b)),
    );
    let statuses = [response_a.status, response_b.status];
    assert!(
        statuses.contains(&StatusCode::OK) && statuses.contains(&StatusCode::CONFLICT),
        "expected one 200 and one 409, got {statuses:?}: a={} b={}",
        response_a.text,
        response_b.text
    );
    let winner = if response_a.status == StatusCode::OK {
        &response_a
    } else {
        &response_b
    };
    let loser = if response_a.status == StatusCode::OK {
        &response_b
    } else {
        &response_a
    };
    assert_eq!(winner.body["revision"], 4);
    loser.assert_error(StatusCode::CONFLICT, "revision_conflict");
    assert_eq!(loser.body["error"]["details"]["revision"], 4);

    let final_get = send(&app, Method::GET, ENDPOINT, session.read_headers(), None).await;
    assert_eq!(final_get.header("etag"), Some("W/\"4\""));
    assert_eq!(final_get.body["revision"], 4);
    let expected_winner = if response_a.status == StatusCode::OK {
        &body_a
    } else {
        &body_b
    };
    assert_eq!(final_get.body["roles"], expected_winner["roles"]);
    assert_eq!(
        audit_rows(&app.pool, "instance.model_defaults.updated")
            .await
            .len(),
        3
    );
}

fn role_item<'a>(body: &'a Value, key: &str) -> &'a Value {
    body["items"]
        .as_array()
        .expect("role items")
        .iter()
        .find(|item| item["key"] == key)
        .unwrap_or_else(|| panic!("missing role {key} in {body}"))
}

fn agent_item<'a>(body: &'a Value, name: &str) -> &'a Value {
    body["items"]
        .as_array()
        .expect("agent items")
        .iter()
        .find(|item| item["name"] == name)
        .unwrap_or_else(|| panic!("missing agent {name} in {body}"))
}

async fn queue_programmer_task(
    app: &TestApp,
    project_id: Uuid,
    owner: Uuid,
    title: &str,
    now: OffsetDateTime,
) -> Uuid {
    let service = QueueService::new(app.pool.clone());
    let task = service
        .create_task(&CreateTaskInput {
            required_capabilities: Vec::new(),
            team_id: None,
            project_id,
            parent_id: None,
            title: title.to_owned(),
            description: Some("Inheritance test task".to_owned()),
            kind: atrium_core::TaskKind::Implementation,
            priority: 5,
            role_key: Some("programmer".to_owned()),
            acceptance_criteria: Some("Payload carries effective model.".to_owned()),
            retry_guidance: None,
            actor: QueueActor::User(owner),
            now,
        })
        .await
        .expect("create task");
    service
        .queue_task(&QueueTaskRequest {
            task_id: task.id,
            expected_revision: None,
            payload: Some(json!({})),
            priority: None,
            actor: QueueActor::User(owner),
            now,
        })
        .await
        .expect("queue task");
    task.id
}

async fn claim_run_task_payload(app: &TestApp, token: &str, worker_id: Uuid) -> RunTaskPayload {
    let mut headers = bearer_headers(token);
    headers.insert(
        HeaderName::from_static("x-atrium-protocol"),
        HeaderValue::from_static("1"),
    );
    let body = serde_json::to_value(ClaimRequest {
        worker_id: WorkerId::from_uuid(worker_id),
        available_slots: 1,
        supported_kinds: vec![CommandKind::RunTask],
        wait_ms: 0,
    })
    .expect("claim body");
    let response = send_json(
        app,
        Method::POST,
        "/api/v1/worker/commands/claim",
        headers,
        Some(&body),
    )
    .await;
    assert_eq!(response.status, StatusCode::OK, "{}", response.text);
    let parsed: ClaimResponse = serde_json::from_value(response.body).expect("claim response");
    match parsed.command.payload {
        CommandPayload::RunTask(payload) => payload,
        other => panic!("expected run_task payload, got {other:?}"),
    }
}

#[tokio::test]
async fn defaults_inherit_into_project_roles_agents_and_run_payloads_preserving_overrides() {
    let Some(db) = migrated_test_db_or_skip("ats09_inheritance").await else {
        return;
    };
    let now = dt("2026-09-04T10:00:00.000Z");
    let app = TestApp::new(&db, now);
    let owner = seed_account(&app.pool, "ats09-inherit-owner@example.test", "owner").await;
    let project = seed_project(&app.pool, "ats09-inherit", "AT-S09 Inheritance", owner).await;
    let session = login(&app, "ats09-inherit-owner@example.test").await;
    let roles_path = format!("/api/v1/projects/{project}/roles?limit=100");
    let agents_path = format!("/api/v1/projects/{project}/agents?limit=100");

    // With no project overrides, all four canonical roles inherit the instance defaults.
    let roles = send(&app, Method::GET, &roles_path, session.read_headers(), None).await;
    assert_eq!(roles.status, StatusCode::OK, "{}", roles.text);
    assert_eq!(
        role_item(&roles.body, "orchestrator")["effective_model"],
        "openai/gpt-6.3-astra#high"
    );
    assert_eq!(
        role_item(&roles.body, "reviewer")["effective_model"],
        "openai/gpt-6.3-astra#high"
    );
    assert_eq!(
        role_item(&roles.body, "programmer")["effective_model"],
        "deepseek/deepseek-flash"
    );
    assert_eq!(
        role_item(&roles.body, "qa")["effective_model"],
        "deepseek/deepseek-flash"
    );
    assert!(role_item(&roles.body, "programmer").get("model").is_none());

    let agents = send(
        &app,
        Method::GET,
        &agents_path,
        session.read_headers(),
        None,
    )
    .await;
    assert_eq!(agents.status, StatusCode::OK, "{}", agents.text);
    assert_eq!(
        agent_item(&agents.body, "Aria")["effective_model"],
        "openai/gpt-6.3-astra#high"
    );
    assert_eq!(
        agent_item(&agents.body, "Milo")["effective_model"],
        "deepseek/deepseek-flash"
    );
    assert_eq!(
        agent_item(&agents.body, "Vera")["effective_model"],
        "openai/gpt-6.3-astra#high"
    );
    assert_eq!(
        agent_item(&agents.body, "Quinn")["effective_model"],
        "deepseek/deepseek-flash"
    );

    // Explicit project role and agent overrides win over the instance defaults.
    sqlx::query("UPDATE roles SET model = $3 WHERE project_id = $1 AND key = $2")
        .bind(project)
        .bind("programmer")
        .bind("anthropic/claude-explicit#max")
        .execute(&app.pool)
        .await
        .expect("set explicit role model");
    sqlx::query("UPDATE agent_instances SET model = $2 WHERE project_id = $1 AND name = 'Vera'")
        .bind(project)
        .bind("google/gemini-explicit")
        .execute(&app.pool)
        .await
        .expect("set explicit agent model");

    let with_overrides = send(&app, Method::GET, &roles_path, session.read_headers(), None).await;
    assert_eq!(
        with_overrides.status,
        StatusCode::OK,
        "{}",
        with_overrides.text
    );
    assert_eq!(
        role_item(&with_overrides.body, "programmer")["model"],
        "anthropic/claude-explicit#max"
    );
    assert_eq!(
        role_item(&with_overrides.body, "programmer")["effective_model"],
        "anthropic/claude-explicit#max"
    );
    let agents_with_overrides = send(
        &app,
        Method::GET,
        &agents_path,
        session.read_headers(),
        None,
    )
    .await;
    assert_eq!(
        agent_item(&agents_with_overrides.body, "Milo")["effective_model"],
        "anthropic/claude-explicit#max"
    );
    assert_eq!(
        agent_item(&agents_with_overrides.body, "Vera")["effective_model"],
        "google/gemini-explicit"
    );

    // Changing instance defaults propagates to non-overridden roles/agents, while explicit
    // project role and agent overrides stay in place.
    let updated_roles = json!({
        "orchestrator": {"model": "openai/gpt-6.3-astra", "variant": "max"},
        "reviewer": {"model": "openai/gpt-next", "variant": null},
        "programmer": {"model": "deepseek/deepseek-v4", "variant": "low"},
        "qa": {"model": "deepseek/deepseek-pro", "variant": "medium"}
    });
    let put = send_json(
        &app,
        Method::PUT,
        ENDPOINT,
        session.mutation_headers(),
        Some(&json!({"expected_revision": 1, "roles": updated_roles})),
    )
    .await;
    assert_eq!(put.status, StatusCode::OK, "{}", put.text);

    let after_update = send(&app, Method::GET, &roles_path, session.read_headers(), None).await;
    assert_eq!(
        role_item(&after_update.body, "orchestrator")["effective_model"],
        "openai/gpt-6.3-astra#max"
    );
    assert_eq!(
        role_item(&after_update.body, "reviewer")["effective_model"],
        "openai/gpt-next"
    );
    assert_eq!(
        role_item(&after_update.body, "programmer")["effective_model"],
        "anthropic/claude-explicit#max"
    );
    assert_eq!(
        role_item(&after_update.body, "qa")["effective_model"],
        "deepseek/deepseek-pro#medium"
    );
    let agents_after_update = send(
        &app,
        Method::GET,
        &agents_path,
        session.read_headers(),
        None,
    )
    .await;
    assert_eq!(
        agent_item(&agents_after_update.body, "Aria")["effective_model"],
        "openai/gpt-6.3-astra#max"
    );
    assert_eq!(
        agent_item(&agents_after_update.body, "Milo")["effective_model"],
        "anthropic/claude-explicit#max"
    );
    assert_eq!(
        agent_item(&agents_after_update.body, "Vera")["effective_model"],
        "google/gemini-explicit"
    );
    assert_eq!(
        agent_item(&agents_after_update.body, "Quinn")["effective_model"],
        "deepseek/deepseek-pro#medium"
    );

    // Claimed run_task payloads carry the effective agent and reviewer model references.
    let worker_a = seed_worker(&app.pool, "ats09-inherit-worker-a").await;
    let (token_a, _) = create_agent_token(
        &app.pool,
        owner,
        &[project],
        &["worker:claim"],
        Some(worker_a),
    )
    .await;
    let first_task =
        queue_programmer_task(&app, project, owner, "Inherit explicit role override", now).await;
    let payload_a = claim_run_task_payload(&app, &token_a, worker_a).await;
    assert_eq!(payload_a.task.role_key.as_deref(), Some("programmer"));
    assert_eq!(
        payload_a.agent_model.as_deref(),
        Some("anthropic/claude-explicit#max")
    );
    assert_eq!(
        payload_a.reviewer_model.as_deref(),
        Some("google/gemini-explicit"),
        "the explicit reviewer agent override wins over the role/global default"
    );
    assert!(payload_a.validate().is_ok());
    p7_03_support::cancel_running_task(&app, &session, first_task).await;

    // Clearing the explicit role override makes the task inherit the new global programmer default.
    sqlx::query("UPDATE roles SET model = NULL WHERE project_id = $1 AND key = 'programmer'")
        .bind(project)
        .execute(&app.pool)
        .await
        .expect("clear explicit role model");
    let worker_b = seed_worker(&app.pool, "ats09-inherit-worker-b").await;
    let (token_b, _) = create_agent_token(
        &app.pool,
        owner,
        &[project],
        &["worker:claim"],
        Some(worker_b),
    )
    .await;
    queue_programmer_task(&app, project, owner, "Inherit global default", now).await;
    let payload_b = claim_run_task_payload(&app, &token_b, worker_b).await;
    assert_eq!(
        payload_b.agent_model.as_deref(),
        Some("deepseek/deepseek-v4#low")
    );
    assert_eq!(
        payload_b.reviewer_model.as_deref(),
        Some("google/gemini-explicit"),
        "the explicit reviewer agent override remains authoritative"
    );
    assert!(payload_b.validate().is_ok());
}

async fn apply_migrations_through_0049(pool: &PgPool) {
    atrium_server::db::migrations::MIGRATOR
        .run_to(49, pool)
        .await
        .expect("apply pre-upgrade migrations");
}

#[tokio::test]
async fn migration_0050_seeds_defaults_and_preserves_explicit_project_exceptions() {
    let Some(db) = empty_test_db_or_skip("ats09_migration_0050").await else {
        return;
    };
    apply_migrations_through_0049(db.pool()).await;
    let owner = seed_account(db.pool(), "ats09-mig-owner@example.test", "owner").await;
    let project = seed_project(db.pool(), "ats09-mig", "Migration Project", owner).await;

    // Explicit per-project role and agent model exceptions exist before the migration.
    sqlx::query("UPDATE roles SET model = $3 WHERE project_id = $1 AND key = $2")
        .bind(project)
        .bind("programmer")
        .bind("anthropic/claude-explicit")
        .execute(db.pool())
        .await
        .expect("set explicit role model");
    sqlx::query("UPDATE roles SET model = $3 WHERE project_id = $1 AND key = $2")
        .bind(project)
        .bind("orchestrator")
        .bind("openai/gpt-existing#high")
        .execute(db.pool())
        .await
        .expect("set explicit orchestrator model");
    sqlx::query("UPDATE agent_instances SET model = $3 WHERE project_id = $1 AND name = $2")
        .bind(project)
        .bind("Vera")
        .bind("google/gemini-explicit")
        .execute(db.pool())
        .await
        .expect("set explicit agent model");

    let migration = include_str!("../migrations/0050_global_role_model_defaults.sql");
    sqlx::raw_sql(migration)
        .execute(db.pool())
        .await
        .expect("apply 0050 migration");

    // The singleton is seeded at revision 1 with the four built-in defaults.
    let (revision, missing_roles): (i64, i64) = sqlx::query_as(
        "SELECT revision, \
         (SELECT count(*) FROM instance_role_model_defaults) \
         FROM instance_settings WHERE id = '00000000-0000-0000-0000-000000000001'::uuid",
    )
    .fetch_one(db.pool())
    .await
    .expect("settings row");
    assert_eq!(revision, 1);
    assert_eq!(
        missing_roles,
        i64::try_from(MODEL_DEFAULT_ROLE_KEYS.len()).unwrap()
    );
    assert_eq!(
        stored_role_defaults(db.pool()).await,
        vec![
            (
                "orchestrator".to_owned(),
                "openai/gpt-6.3-astra".to_owned(),
                Some("high".to_owned())
            ),
            (
                "programmer".to_owned(),
                "deepseek/deepseek-flash".to_owned(),
                None
            ),
            ("qa".to_owned(), "deepseek/deepseek-flash".to_owned(), None),
            (
                "reviewer".to_owned(),
                "openai/gpt-6.3-astra".to_owned(),
                Some("high".to_owned())
            ),
        ]
    );

    // Explicit exceptions are preserved; rows without an override remain null and inherit.
    let role_models: Vec<(String, Option<String>)> =
        sqlx::query_as("SELECT key, model FROM roles WHERE project_id = $1 ORDER BY key")
            .bind(project)
            .fetch_all(db.pool())
            .await
            .expect("role models");
    let role_map: std::collections::BTreeMap<_, _> = role_models.into_iter().collect();
    assert_eq!(
        role_map.get("programmer").and_then(Option::as_deref),
        Some("anthropic/claude-explicit")
    );
    assert_eq!(
        role_map.get("orchestrator").and_then(Option::as_deref),
        Some("openai/gpt-existing#high")
    );
    assert_eq!(role_map.get("reviewer").and_then(Option::as_deref), None);
    assert_eq!(role_map.get("qa").and_then(Option::as_deref), None);

    let agent_models: Vec<(String, Option<String>)> = sqlx::query_as(
        "SELECT name, model FROM agent_instances WHERE project_id = $1 ORDER BY name",
    )
    .bind(project)
    .fetch_all(db.pool())
    .await
    .expect("agent models");
    let agent_map: std::collections::BTreeMap<_, _> = agent_models.into_iter().collect();
    assert_eq!(
        agent_map.get("Vera").and_then(Option::as_deref),
        Some("google/gemini-explicit")
    );
    assert_eq!(agent_map.get("Aria").and_then(Option::as_deref), None);

    // Re-applying the migration is idempotent and preserves an operator-modified default and all
    // explicit project exceptions.
    sqlx::query(
        "UPDATE instance_role_model_defaults SET model = $2, variant = $3 WHERE role_key = $1",
    )
    .bind("programmer")
    .bind("deepseek/custom-default")
    .bind("max")
    .execute(db.pool())
    .await
    .expect("customize global default");
    sqlx::raw_sql(migration)
        .execute(db.pool())
        .await
        .expect("reapply 0050 migration");
    let persisted = stored_role_defaults(db.pool()).await;
    let programmer = persisted
        .iter()
        .find(|(key, _, _)| key == "programmer")
        .expect("programmer default");
    assert_eq!(programmer.1, "deepseek/custom-default");
    assert_eq!(programmer.2.as_deref(), Some("max"));
    let programmer_role: Option<String> =
        sqlx::query_scalar("SELECT model FROM roles WHERE project_id = $1 AND key = 'programmer'")
            .bind(project)
            .fetch_one(db.pool())
            .await
            .expect("explicit programmer role model");
    assert_eq!(
        programmer_role.as_deref(),
        Some("anthropic/claude-explicit")
    );

    // Embedded migration inventory includes 0050; applying pending SQLx metadata on an empty DB
    // still yields the same seed values.
    assert!(migrations::embedded_versions().contains(&50));
    let fresh = migrated_test_db_or_skip("ats09_migration_0050_fresh").await;
    if let Some(fresh) = fresh {
        // A clean database migrated through the embedded migrator carries the built-in defaults.
        assert_eq!(
            stored_role_defaults(fresh.pool()).await,
            vec![
                (
                    "orchestrator".to_owned(),
                    "openai/gpt-6.3-astra".to_owned(),
                    Some("high".to_owned())
                ),
                (
                    "programmer".to_owned(),
                    "deepseek/deepseek-flash".to_owned(),
                    None
                ),
                ("qa".to_owned(), "deepseek/deepseek-flash".to_owned(), None),
                (
                    "reviewer".to_owned(),
                    "openai/gpt-6.3-astra".to_owned(),
                    Some("high".to_owned())
                ),
            ]
        );
    }

    // Contract built-in defaults cover all four roles and match the seeded values.
    let built_in = RoleModelDefaults::built_in_defaults();
    assert_eq!(
        built_in.entries().map(|(role_key, _)| role_key).to_vec(),
        MODEL_DEFAULT_ROLE_KEYS.to_vec()
    );
    assert_eq!(
        built_in.orchestrator,
        RoleModelDefault::new("openai/gpt-6.3-astra", Some("high"))
    );
    assert_eq!(
        built_in.programmer,
        RoleModelDefault::new("deepseek/deepseek-flash", None)
    );
}
