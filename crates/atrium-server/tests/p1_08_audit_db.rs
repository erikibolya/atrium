//! P1-08 real-PostgreSQL audit repository tests.
//!
//! These tests require PostgreSQL 17 via `TEST_DATABASE_URL` or `DATABASE_URL`. When neither is
//! set they print a skip message and return; they never mock SQL or transactions.

mod support;

use std::time::Duration;

use atrium_core::redaction::{REDACTED, RedactionConfig};
use atrium_server::audit::{
    AuditAction, AuditActor, AuditActorType, AuditError, AuditEventRow, AuditOutcome, AuditQuery,
    AuditRecord, AuditRepository,
};
use serde_json::{Value, json};
use sqlx::{PgPool, Row};
use time::Duration as TimeDuration;
use uuid::Uuid;

use support::db::migrated_test_db_or_skip;

async fn insert_account(pool: &PgPool, email: &str) -> Uuid {
    let id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO accounts (id, email, display_name) VALUES ($1, $2, 'Audit Test User')",
    )
    .bind(id)
    .bind(email)
    .execute(pool)
    .await
    .expect("insert account");
    id
}

async fn insert_project(pool: &PgPool, created_by: Uuid, slug: &str) -> Uuid {
    let id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO projects (id, name, slug, created_by) VALUES ($1, 'Audit Test Project', $2, $3)",
    )
    .bind(id)
    .bind(slug)
    .bind(created_by)
    .execute(pool)
    .await
    .expect("insert project");
    id
}

async fn listed_ids(repository: &AuditRepository, query: &AuditQuery) -> Vec<Uuid> {
    repository
        .list(query)
        .await
        .expect("list audit events")
        .events
        .into_iter()
        .map(|event| event.id)
        .collect()
}

const TOKEN_METADATA_SECRETS: [&str; 8] = [
    "TEST_MetadataPassword",
    "TEST_BearerHeader",
    "TEST_ApiKeyValue",
    "TEST_DbPassword",
    "TEST_NestedSecret",
    "TEST_IpBearer",
    "TEST_UaPassword",
    "atr_pat_TESTprefix",
];

fn token_metadata_fixture(token_id: Uuid) -> Value {
    json!({
        "token_id": token_id.to_string(),
        "token_prefix": "atr_pat_TESTprefix",
        "password": "TEST_MetadataPassword",
        "details": {
            "Authorization": "Bearer TEST_BearerHeader",
            "api_key": "TEST_ApiKeyValue",
            "database_url": "postgres://atrium:TEST_DbPassword@db.internal:5432/atrium",
            "note": "kept context",
            "nested": [{"secret": "TEST_NestedSecret", "safe": "visible"}]
        }
    })
}

fn assert_token_row_redacted(row: &AuditEventRow, token_id: Uuid) {
    assert_eq!(row.id.get_version_num(), 7);
    assert!(row.seq > 0);
    assert_eq!(row.actor_type, AuditActorType::User);
    assert_eq!(row.actor_token_id, Some(token_id));
    assert_eq!(row.action, "token.created");
    assert_eq!(row.target_type.as_deref(), Some("token"));
    assert_eq!(row.target_id, Some(token_id));
    assert_eq!(row.outcome, AuditOutcome::Success);

    let serialized = serde_json::to_string(row).expect("serialize row");
    for secret in TOKEN_METADATA_SECRETS {
        assert!(!serialized.contains(secret), "row leaked {secret}");
    }
    assert_eq!(row.metadata["token_id"], token_id.to_string());
    assert_eq!(row.metadata["token_prefix"], REDACTED);
    assert_eq!(row.metadata["password"], REDACTED);
    assert_eq!(row.metadata["details"]["Authorization"], REDACTED);
    assert_eq!(row.metadata["details"]["api_key"], REDACTED);
    assert_eq!(
        row.metadata["details"]["database_url"],
        "postgres://[REDACTED]@db.internal:5432/atrium"
    );
    assert_eq!(row.metadata["details"]["note"], "kept context");
    assert_eq!(row.metadata["details"]["nested"][0]["secret"], REDACTED);
    assert_eq!(row.metadata["details"]["nested"][0]["safe"], "visible");
    assert!(
        row.ip_address
            .as_deref()
            .is_some_and(|value| value.contains("203.0.113.7") && !value.contains("TEST_IpBearer"))
    );
    assert!(row.user_agent.as_deref().is_some_and(
        |value| value.contains("AtriumTest/1.0") && !value.contains("TEST_UaPassword")
    ));
}

async fn assert_raw_token_row_redacted(pool: &PgPool, row: &AuditEventRow, token_id: Uuid) {
    let raw = sqlx::query(
        "SELECT metadata::text AS metadata_text, ip_address, user_agent FROM audit_events WHERE id = $1",
    )
    .bind(row.id)
    .fetch_one(pool)
    .await
    .expect("read raw audit row");
    let metadata_text: String = raw.try_get("metadata_text").expect("metadata text");
    let ip: Option<String> = raw.try_get("ip_address").expect("ip address");
    let user_agent: Option<String> = raw.try_get("user_agent").expect("user agent");
    for secret in TOKEN_METADATA_SECRETS {
        assert!(
            !metadata_text.contains(secret),
            "raw metadata leaked {secret}"
        );
        assert!(!ip.as_deref().unwrap_or_default().contains(secret));
        assert!(!user_agent.as_deref().unwrap_or_default().contains(secret));
    }
    assert!(metadata_text.contains(&token_id.to_string()));
    assert!(metadata_text.contains("kept context"));
}

#[tokio::test]
async fn record_persists_redacted_event_and_token_metadata() {
    let Some(db) =
        migrated_test_db_or_skip("record_persists_redacted_event_and_token_metadata").await
    else {
        return;
    };
    let pool = db.pool();
    let account_id = insert_account(pool, "audit-owner@example.test").await;
    let project_id = insert_project(pool, account_id, "audit-redaction").await;
    let token_id = Uuid::now_v7();
    let request_id = Uuid::now_v7();
    let repository = AuditRepository::new(pool.clone());
    let record = AuditRecord::new(
        AuditActor::user(account_id).with_token_id(token_id),
        AuditAction::TokenCreated,
    )
    .with_project_id(project_id)
    .with_target_ref("token", token_id)
    .with_request_id(request_id)
    .with_metadata(token_metadata_fixture(token_id))
    .with_ip_address("203.0.113.7 Bearer TEST_IpBearer")
    .with_user_agent("AtriumTest/1.0 password=TEST_UaPassword");

    let row = repository
        .record(&record)
        .await
        .expect("record audit event");
    assert_eq!(row.actor_id, Some(account_id));
    assert_eq!(row.actor_account_id, Some(account_id));
    assert_eq!(row.project_id, Some(project_id));
    assert_eq!(row.request_id, Some(request_id));
    assert_token_row_redacted(&row, token_id);
    assert_raw_token_row_redacted(pool, &row, token_id).await;

    db.cleanup().await.expect("cleanup test database");
}

#[tokio::test]
async fn login_failure_audit_is_standalone_and_never_stores_password() {
    let Some(db) =
        migrated_test_db_or_skip("login_failure_audit_is_standalone_and_never_stores_password")
            .await
    else {
        return;
    };
    let pool = db.pool();
    let request_id = Uuid::now_v7();
    let repository = AuditRepository::new(pool.clone());
    let record = AuditRecord::new(AuditActor::anonymous(), AuditAction::AuthLoginFailed)
        .with_outcome(AuditOutcome::Failure)
        .with_request_id(request_id)
        .with_metadata(json!({
            "email": "alice@example.test",
            "reason": "invalid_credentials",
            "password": "TEST_LoginPassword",
            "attempt": 1
        }))
        .with_ip_address("203.0.113.9")
        .with_user_agent("Mozilla/5.0");

    let row = repository
        .record(&record)
        .await
        .expect("record login failure");
    assert_eq!(row.action, "auth.login.failed");
    assert_eq!(row.outcome, AuditOutcome::Failure);
    assert_eq!(row.actor_type, AuditActorType::Anonymous);
    assert_eq!(row.actor_id, None);
    assert_eq!(row.actor_account_id, None);
    assert_eq!(row.actor_token_id, None);
    assert_eq!(row.project_id, None);
    assert_eq!(row.target_type, None);
    assert_eq!(row.target_id, None);
    assert_eq!(row.request_id, Some(request_id));
    assert_eq!(row.metadata["email"], "alice@example.test");
    assert_eq!(row.metadata["reason"], "invalid_credentials");
    assert_eq!(row.metadata["password"], REDACTED);
    assert_eq!(row.metadata["attempt"], 1);
    assert_eq!(row.ip_address.as_deref(), Some("203.0.113.9"));

    let metadata_text: String =
        sqlx::query_scalar("SELECT metadata::text FROM audit_events WHERE id = $1")
            .bind(row.id)
            .fetch_one(pool)
            .await
            .expect("read raw metadata");
    assert!(!metadata_text.contains("TEST_LoginPassword"));
    assert!(!metadata_text.contains("password\":\"TEST_"));

    db.cleanup().await.expect("cleanup test database");
}

#[tokio::test]
async fn record_with_config_applies_known_secrets_and_bounds_metadata() {
    let Some(db) =
        migrated_test_db_or_skip("record_with_config_applies_known_secrets_and_bounds_metadata")
            .await
    else {
        return;
    };
    let pool = db.pool();
    let repository = AuditRepository::new(pool.clone());
    let config = RedactionConfig::new()
        .with_known_secret("TEST_KnownSecretValue")
        .with_max_chars(120);
    let record = AuditRecord::new(AuditActor::system(), AuditAction::TokenAuthFailed)
        .with_outcome(AuditOutcome::Failure)
        .with_metadata(json!({
            "note": "saw TEST_KnownSecretValue here",
            "long": "x".repeat(500),
            "safe": "kept"
        }));

    let row = repository
        .record_with_config(&record, &config)
        .await
        .expect("record with config");
    assert_eq!(row.actor_type, AuditActorType::System);
    assert_eq!(row.outcome, AuditOutcome::Failure);
    assert_eq!(row.metadata["note"], "saw [REDACTED] here");
    assert_eq!(row.metadata["safe"], "kept");
    let long = row.metadata["long"].as_str().expect("long string");
    assert_eq!(long.chars().count(), 120);
    assert!(long.ends_with("…[truncated]"));
    let serialized = serde_json::to_string(&row).expect("serialize row");
    assert!(!serialized.contains("TEST_KnownSecretValue"));

    db.cleanup().await.expect("cleanup test database");
}

#[tokio::test]
async fn record_in_tx_commits_and_rolls_back_with_state_mutation() {
    let Some(db) =
        migrated_test_db_or_skip("record_in_tx_commits_and_rolls_back_with_state_mutation").await
    else {
        return;
    };
    let pool = db.pool();
    let account_id = insert_account(pool, "tx-user@example.test").await;
    let project_id = insert_project(pool, account_id, "tx-audit").await;

    let mut tx = pool.begin().await.expect("begin commit transaction");
    sqlx::query("UPDATE accounts SET display_name = 'Changed' WHERE id = $1")
        .bind(account_id)
        .execute(&mut *tx)
        .await
        .expect("update account");
    let committed = AuditRepository::record_in_tx(
        &mut tx,
        &AuditRecord::new(AuditActor::user(account_id), AuditAction::AccountUpdated)
            .with_project_id(project_id)
            .with_target_ref("account", account_id)
            .with_metadata_field("field", "display_name"),
    )
    .await
    .expect("record in tx");
    tx.commit().await.expect("commit transaction");
    assert_eq!(committed.metadata["field"], "display_name");

    let display_name: String =
        sqlx::query_scalar("SELECT display_name FROM accounts WHERE id = $1")
            .bind(account_id)
            .fetch_one(pool)
            .await
            .expect("read account");
    assert_eq!(display_name, "Changed");
    let count: i64 = sqlx::query_scalar("SELECT count(*) FROM audit_events")
        .fetch_one(pool)
        .await
        .expect("count audit events");
    assert_eq!(count, 1);

    let mut tx = pool.begin().await.expect("begin rollback transaction");
    sqlx::query("UPDATE accounts SET display_name = 'RolledBack' WHERE id = $1")
        .bind(account_id)
        .execute(&mut *tx)
        .await
        .expect("update account in rollback tx");
    AuditRepository::record_in_tx(
        &mut tx,
        &AuditRecord::new(AuditActor::user(account_id), AuditAction::AccountUpdated)
            .with_project_id(project_id)
            .with_target_ref("account", account_id),
    )
    .await
    .expect("record rollback event");
    tx.rollback().await.expect("rollback transaction");

    let display_name: String =
        sqlx::query_scalar("SELECT display_name FROM accounts WHERE id = $1")
            .bind(account_id)
            .fetch_one(pool)
            .await
            .expect("read account after rollback");
    assert_eq!(display_name, "Changed");
    let count: i64 = sqlx::query_scalar("SELECT count(*) FROM audit_events")
        .fetch_one(pool)
        .await
        .expect("count audit events after rollback");
    assert_eq!(count, 1);

    let mut tx = pool.begin().await.expect("begin failed-audit transaction");
    sqlx::query("UPDATE accounts SET display_name = 'MustRollback' WHERE id = $1")
        .bind(account_id)
        .execute(&mut *tx)
        .await
        .expect("update account before failed audit");
    let missing_project = Uuid::now_v7();
    let failed = AuditRepository::record_in_tx(
        &mut tx,
        &AuditRecord::new(AuditActor::user(account_id), AuditAction::ProjectUpdated)
            .with_project_id(missing_project)
            .with_metadata_field("password", "TEST_TxAuditSecret"),
    )
    .await;
    let error = failed.expect_err("audit insert with missing project must fail");
    assert!(matches!(error, AuditError::Database(_)));
    assert!(!error.to_string().contains("TEST_TxAuditSecret"));
    tx.rollback()
        .await
        .expect("rollback failed-audit transaction");
    let display_name: String =
        sqlx::query_scalar("SELECT display_name FROM accounts WHERE id = $1")
            .bind(account_id)
            .fetch_one(pool)
            .await
            .expect("read account after failed audit");
    assert_eq!(display_name, "Changed");
    let count: i64 = sqlx::query_scalar("SELECT count(*) FROM audit_events")
        .fetch_one(pool)
        .await
        .expect("count audit events after failed audit");
    assert_eq!(count, 1);

    db.cleanup().await.expect("cleanup test database");
}

#[tokio::test]
async fn audit_events_triggers_reject_update_delete_and_truncate() {
    let Some(db) =
        migrated_test_db_or_skip("audit_events_triggers_reject_update_delete_and_truncate").await
    else {
        return;
    };
    let pool = db.pool();
    let repository = AuditRepository::new(pool.clone());
    let row = repository
        .record(&AuditRecord::new(
            AuditActor::system(),
            AuditAction::ProjectCreated,
        ))
        .await
        .expect("record audit event");

    let update = sqlx::query("UPDATE audit_events SET action = 'tampered' WHERE id = $1")
        .bind(row.id)
        .execute(pool)
        .await;
    assert!(update.is_err(), "UPDATE must be rejected by trigger");
    let delete = sqlx::query("DELETE FROM audit_events WHERE id = $1")
        .bind(row.id)
        .execute(pool)
        .await;
    assert!(delete.is_err(), "DELETE must be rejected by trigger");
    let truncate = sqlx::query("TRUNCATE TABLE audit_events")
        .execute(pool)
        .await;
    assert!(truncate.is_err(), "TRUNCATE must be rejected by trigger");

    let action: String = sqlx::query_scalar("SELECT action FROM audit_events WHERE id = $1")
        .bind(row.id)
        .fetch_one(pool)
        .await
        .expect("read unchanged audit row");
    assert_eq!(action, "project.created");
    let count: i64 = sqlx::query_scalar("SELECT count(*) FROM audit_events")
        .fetch_one(pool)
        .await
        .expect("count audit events");
    assert_eq!(count, 1);

    db.cleanup().await.expect("cleanup test database");
}

#[allow(clippy::too_many_lines)]
#[tokio::test]
async fn list_filters_paginates_and_isolates_projects() {
    let Some(db) = migrated_test_db_or_skip("list_filters_paginates_and_isolates_projects").await
    else {
        return;
    };
    let pool = db.pool();
    let account_one = insert_account(pool, "audit-one@example.test").await;
    let account_two = insert_account(pool, "audit-two@example.test").await;
    let project_one = insert_project(pool, account_one, "audit-project-one").await;
    let project_two = insert_project(pool, account_two, "audit-project-two").await;
    let token_id = Uuid::now_v7();
    let request_one = Uuid::now_v7();
    let request_five = Uuid::now_v7();
    let repository = AuditRepository::new(pool.clone());

    let event_one = repository
        .record(
            &AuditRecord::new(AuditActor::user(account_one), AuditAction::ProjectCreated)
                .with_project_id(project_one)
                .with_target_ref("project", project_one)
                .with_request_id(request_one)
                .with_metadata_field("safe", "one"),
        )
        .await
        .expect("record event one");
    tokio::time::sleep(Duration::from_millis(20)).await;
    let event_two = repository
        .record(
            &AuditRecord::new(AuditActor::user(account_one), AuditAction::MembershipAdded)
                .with_project_id(project_one)
                .with_target_ref("account", account_one)
                .with_metadata_field("safe", "two"),
        )
        .await
        .expect("record event two");
    let boundary = event_two.created_at + TimeDuration::milliseconds(1);
    tokio::time::sleep(Duration::from_millis(20)).await;
    let event_three = repository
        .record(
            &AuditRecord::new(
                AuditActor::user(account_one).with_token_id(token_id),
                AuditAction::TokenCreated,
            )
            .with_project_id(project_one)
            .with_target_ref("token", token_id),
        )
        .await
        .expect("record event three");
    let event_four = repository
        .record(
            &AuditRecord::new(AuditActor::user(account_two), AuditAction::ProjectUpdated)
                .with_project_id(project_two)
                .with_target_ref("project", project_two),
        )
        .await
        .expect("record event four");
    let event_five = repository
        .record(
            &AuditRecord::new(AuditActor::anonymous(), AuditAction::AuthLoginFailed)
                .with_outcome(AuditOutcome::Failure)
                .with_project_id(project_one)
                .with_request_id(request_five),
        )
        .await
        .expect("record event five");

    let page_one = repository
        .list(&AuditQuery {
            limit: Some(2),
            ..AuditQuery::default()
        })
        .await
        .expect("list first page");
    assert!(page_one.has_more);
    assert_eq!(
        page_one
            .events
            .iter()
            .map(|event| event.id)
            .collect::<Vec<_>>(),
        vec![event_five.id, event_four.id]
    );
    assert_eq!(page_one.next_before_seq, Some(event_four.seq));

    let page_two = repository
        .list(&AuditQuery {
            limit: Some(2),
            before_seq: page_one.next_before_seq,
            ..AuditQuery::default()
        })
        .await
        .expect("list second page");
    assert!(page_two.has_more);
    assert_eq!(
        page_two
            .events
            .iter()
            .map(|event| event.id)
            .collect::<Vec<_>>(),
        vec![event_three.id, event_two.id]
    );
    assert_eq!(page_two.next_before_seq, Some(event_two.seq));

    let page_three = repository
        .list(&AuditQuery {
            limit: Some(2),
            before_seq: page_two.next_before_seq,
            ..AuditQuery::default()
        })
        .await
        .expect("list third page");
    assert!(!page_three.has_more);
    assert_eq!(page_three.next_before_seq, None);
    assert_eq!(
        page_three
            .events
            .iter()
            .map(|event| event.id)
            .collect::<Vec<_>>(),
        vec![event_one.id]
    );

    assert_eq!(
        listed_ids(
            &repository,
            &AuditQuery {
                project_id: Some(project_one),
                ..AuditQuery::default()
            }
        )
        .await,
        vec![event_five.id, event_three.id, event_two.id, event_one.id]
    );
    assert_eq!(
        listed_ids(
            &repository,
            &AuditQuery {
                project_id: Some(project_two),
                ..AuditQuery::default()
            }
        )
        .await,
        vec![event_four.id]
    );
    assert_eq!(
        listed_ids(
            &repository,
            &AuditQuery {
                action: Some("membership.added".to_owned()),
                ..AuditQuery::default()
            }
        )
        .await,
        vec![event_two.id]
    );
    assert_eq!(
        listed_ids(
            &repository,
            &AuditQuery {
                actor_type: Some(AuditActorType::Anonymous),
                ..AuditQuery::default()
            }
        )
        .await,
        vec![event_five.id]
    );
    assert_eq!(
        listed_ids(
            &repository,
            &AuditQuery {
                actor_id: Some(account_one),
                ..AuditQuery::default()
            }
        )
        .await,
        vec![event_three.id, event_two.id, event_one.id]
    );
    assert_eq!(
        listed_ids(
            &repository,
            &AuditQuery {
                actor_account_id: Some(account_two),
                ..AuditQuery::default()
            }
        )
        .await,
        vec![event_four.id]
    );
    assert_eq!(
        listed_ids(
            &repository,
            &AuditQuery {
                actor_token_id: Some(token_id),
                ..AuditQuery::default()
            }
        )
        .await,
        vec![event_three.id]
    );
    assert_eq!(
        listed_ids(
            &repository,
            &AuditQuery {
                target_type: Some("project".to_owned()),
                target_id: Some(project_one),
                ..AuditQuery::default()
            }
        )
        .await,
        vec![event_one.id]
    );
    assert_eq!(
        listed_ids(
            &repository,
            &AuditQuery {
                outcome: Some(AuditOutcome::Failure),
                ..AuditQuery::default()
            }
        )
        .await,
        vec![event_five.id]
    );
    assert_eq!(
        listed_ids(
            &repository,
            &AuditQuery {
                request_id: Some(request_one),
                ..AuditQuery::default()
            }
        )
        .await,
        vec![event_one.id]
    );
    assert_eq!(
        listed_ids(
            &repository,
            &AuditQuery {
                created_after: Some(boundary),
                ..AuditQuery::default()
            }
        )
        .await,
        vec![event_five.id, event_four.id, event_three.id]
    );
    assert_eq!(
        listed_ids(
            &repository,
            &AuditQuery {
                created_before: Some(boundary),
                ..AuditQuery::default()
            }
        )
        .await,
        vec![event_two.id, event_one.id]
    );
    assert_eq!(
        listed_ids(
            &repository,
            &AuditQuery {
                project_id: Some(project_one),
                action: Some("token.created".to_owned()),
                limit: Some(200),
                ..AuditQuery::default()
            }
        )
        .await,
        vec![event_three.id]
    );

    db.cleanup().await.expect("cleanup test database");
}

#[tokio::test]
async fn invalid_records_and_queries_return_safe_errors() {
    const SECRET: &str = "TEST_InvalidAuditSecret";
    let Some(db) = migrated_test_db_or_skip("invalid_records_and_queries_return_safe_errors").await
    else {
        return;
    };
    let pool = db.pool();
    let account_id = insert_account(pool, "audit-invalid@example.test").await;
    let repository = AuditRepository::new(pool.clone());

    let blank_action = AuditRecord::custom(AuditActor::user(account_id), "   ")
        .with_metadata_field("password", SECRET);
    let error = repository
        .record(&blank_action)
        .await
        .expect_err("blank action must fail");
    assert!(matches!(error, AuditError::InvalidRecord(_)));
    assert!(!error.to_string().contains(SECRET));

    let too_long_action = AuditRecord::custom(AuditActor::user(account_id), "x".repeat(201));
    let error = repository
        .record(&too_long_action)
        .await
        .expect_err("oversized action must fail");
    assert!(matches!(error, AuditError::InvalidRecord(_)));

    let non_object_metadata =
        AuditRecord::new(AuditActor::user(account_id), AuditAction::AccountUpdated)
            .with_metadata(json!([SECRET]));
    let error = repository
        .record(&non_object_metadata)
        .await
        .expect_err("non-object metadata must fail");
    assert!(matches!(error, AuditError::InvalidRecord(_)));
    assert!(!error.to_string().contains(SECRET));

    let blank_target = AuditRecord::new(AuditActor::user(account_id), AuditAction::ProjectUpdated)
        .with_target_ref("   ", account_id);
    let error = repository
        .record(&blank_target)
        .await
        .expect_err("blank target type must fail");
    assert!(matches!(error, AuditError::InvalidRecord(_)));

    let oversized_target =
        AuditRecord::new(AuditActor::user(account_id), AuditAction::ProjectUpdated)
            .with_target_ref("t".repeat(101), account_id);
    let error = repository
        .record(&oversized_target)
        .await
        .expect_err("oversized target type must fail");
    assert!(matches!(error, AuditError::InvalidRecord(_)));

    let missing_project =
        AuditRecord::new(AuditActor::user(account_id), AuditAction::ProjectUpdated)
            .with_project_id(Uuid::now_v7())
            .with_metadata_field("password", SECRET);
    let error = repository
        .record(&missing_project)
        .await
        .expect_err("missing project FK must fail");
    assert!(matches!(error, AuditError::Database(_)));
    assert_eq!(error.to_string(), "failed to access the audit log");
    assert!(!error.to_string().contains(SECRET));
    let count: i64 = sqlx::query_scalar("SELECT count(*) FROM audit_events")
        .fetch_one(pool)
        .await
        .expect("count audit events");
    assert_eq!(count, 0);

    let zero_limit = repository
        .list(&AuditQuery {
            limit: Some(0),
            ..AuditQuery::default()
        })
        .await
        .expect_err("zero limit must fail");
    assert!(matches!(zero_limit, AuditError::InvalidQuery(_)));
    let oversized_limit = repository
        .list(&AuditQuery {
            limit: Some(201),
            ..AuditQuery::default()
        })
        .await
        .expect_err("oversized limit must fail");
    assert!(matches!(oversized_limit, AuditError::InvalidQuery(_)));
    let blank_filter = repository
        .list(&AuditQuery {
            action: Some("  ".to_owned()),
            ..AuditQuery::default()
        })
        .await
        .expect_err("blank action filter must fail");
    assert!(matches!(blank_filter, AuditError::InvalidQuery(_)));

    let empty = repository
        .list(&AuditQuery {
            limit: Some(200),
            ..AuditQuery::default()
        })
        .await
        .expect("valid query");
    assert_eq!(empty.events, Vec::new());
    assert!(!empty.has_more);
    assert_eq!(empty.next_before_seq, None);

    db.cleanup().await.expect("cleanup test database");
}

#[tokio::test]
async fn query_results_preserve_redacted_metadata_only() {
    let Some(db) = migrated_test_db_or_skip("query_results_preserve_redacted_metadata_only").await
    else {
        return;
    };
    let pool = db.pool();
    let account_id = insert_account(pool, "audit-query@example.test").await;
    let project_id = insert_project(pool, account_id, "audit-query").await;
    let repository = AuditRepository::new(pool.clone());
    let row = repository
        .record(
            &AuditRecord::new(AuditActor::user(account_id), AuditAction::ProjectArchived)
                .with_project_id(project_id)
                .with_target_ref("project", project_id)
                .with_metadata(json!({
                    "password": "TEST_QueryPassword",
                    "note": "atr_pat_TEST_0123456789abcdefghijklmnopqrstuvwxyz",
                    "safe": "visible"
                })),
        )
        .await
        .expect("record archived event");
    let listed = repository
        .list(&AuditQuery {
            project_id: Some(project_id),
            action: Some("project.archived".to_owned()),
            ..AuditQuery::default()
        })
        .await
        .expect("list project archived events");
    assert_eq!(listed.events.len(), 1);
    let listed_row = &listed.events[0];
    assert_eq!(listed_row.id, row.id);
    assert_eq!(listed_row.metadata["password"], REDACTED);
    assert_eq!(listed_row.metadata["note"], REDACTED);
    assert_eq!(listed_row.metadata["safe"], "visible");
    let serialized: Value = serde_json::to_value(listed_row).expect("serialize listed row");
    let text = serialized.to_string();
    assert!(!text.contains("TEST_QueryPassword"));
    assert!(!text.contains("atr_pat_TEST_"));

    db.cleanup().await.expect("cleanup test database");
}
