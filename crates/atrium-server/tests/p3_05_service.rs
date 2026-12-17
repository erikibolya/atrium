//! P3-05 real-PostgreSQL knowledge service tests: Proposed/Active lifecycle, supersede chains,
//! immutable history, concurrent approvals, project isolation, caps/secrets, idempotency,
//! revision conflicts, archived projects, events and audit rows.

#![allow(clippy::similar_names, clippy::too_many_lines)]

mod support;

use atrium_contracts::knowledge::KnowledgeDocumentStatus;
use atrium_core::knowledge::{
    CitationKind, DocumentStatus, KnowledgeCaps, KnowledgeCitation, KnowledgeDocumentDraft,
    KnowledgeError, KnowledgeScope as CoreScope,
};
use atrium_server::knowledge::{
    ActiveKnowledgeProvider, DecisionContext, IdempotencyContext, KnowledgeRequestMeta,
    KnowledgeService, KnowledgeServiceError, ListKnowledgeFilter, ProposalContext, WriteOutcome,
    request_fingerprint,
};
use atrium_server::tokens::hash_token;
use sqlx::PgPool;
use time::{Duration, OffsetDateTime};
use uuid::Uuid;

use support::db::migrated_test_db_or_skip;

const TASK_ID_FIXTURE: &str = "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e03";
const FAKE_SECRET: &str = "atr_pat_TEST_0123456789abcdefghijklmnopqrstuvwxyz";
const BODY_TEXT: &str = "Always run the tests before finishing and never commit secrets.";

async fn seed_account(pool: &PgPool, email: &str, role: &str) -> Uuid {
    let id = Uuid::now_v7();
    let hash = hash_token("TEST_P305_Password!Value");
    sqlx::query(
        "INSERT INTO accounts (id, email, display_name, password_hash, global_role, status) \
         VALUES ($1, $2, 'Knowledge User', $3, $4, 'active')",
    )
    .bind(id)
    .bind(email)
    .bind(hash)
    .bind(role)
    .execute(pool)
    .await
    .expect("insert account");
    id
}

async fn seed_project(pool: &PgPool, slug: &str, created_by: Uuid) -> Uuid {
    let id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO projects (id, name, slug, default_branch, created_by) \
         VALUES ($1, $2, $3, 'dev', $4)",
    )
    .bind(id)
    .bind(format!("Project {slug}"))
    .bind(slug)
    .bind(created_by)
    .execute(pool)
    .await
    .expect("insert project");
    id
}

fn draft(
    scope: CoreScope,
    stable_key: Option<&str>,
    title: &str,
    body: &str,
) -> KnowledgeDocumentDraft {
    KnowledgeDocumentDraft {
        stable_key: stable_key.map(str::to_owned),
        scope,
        role_key: match scope {
            CoreScope::Project => None,
            CoreScope::Role => Some("programmer".to_owned()),
        },
        title: title.to_owned(),
        summary: Some("Short summary".to_owned()),
        body: body.to_owned(),
        citations: vec![KnowledgeCitation {
            kind: CitationKind::Task,
            reference: TASK_ID_FIXTURE.to_owned(),
            label: Some("Task".to_owned()),
        }],
    }
}

fn proposal_context(project_id: Uuid, account_id: Uuid, now: OffsetDateTime) -> ProposalContext {
    ProposalContext {
        project_id,
        account_id,
        token_id: None,
        now,
        idempotency: None,
        request_meta: KnowledgeRequestMeta::default(),
    }
}

fn decision_context(
    project_id: Uuid,
    document_id: Uuid,
    account_id: Uuid,
    now: OffsetDateTime,
) -> DecisionContext {
    DecisionContext {
        project_id,
        document_id,
        account_id,
        now,
        expected_revision: None,
        if_match: None,
        note: None,
        idempotency: None,
        request_meta: KnowledgeRequestMeta::default(),
    }
}

async fn count_events(pool: &PgPool, project_id: Uuid, event_type: &str) -> i64 {
    sqlx::query_scalar("SELECT count(*) FROM events WHERE project_id = $1 AND type = $2")
        .bind(project_id)
        .bind(event_type)
        .fetch_one(pool)
        .await
        .expect("count events")
}

async fn count_audit(pool: &PgPool, project_id: Uuid, action: &str) -> i64 {
    sqlx::query_scalar("SELECT count(*) FROM audit_events WHERE project_id = $1 AND action = $2")
        .bind(project_id)
        .bind(action)
        .fetch_one(pool)
        .await
        .expect("count audit")
}

async fn audit_metadata_text(pool: &PgPool, project_id: Uuid) -> String {
    let rows: Vec<String> = sqlx::query_scalar(
        "SELECT metadata::text FROM audit_events WHERE project_id = $1 ORDER BY seq",
    )
    .bind(project_id)
    .fetch_all(pool)
    .await
    .expect("audit metadata");
    rows.join("\n")
}

async fn event_payload_text(pool: &PgPool, project_id: Uuid) -> String {
    let rows: Vec<String> =
        sqlx::query_scalar("SELECT payload::text FROM events WHERE project_id = $1 ORDER BY seq")
            .bind(project_id)
            .fetch_all(pool)
            .await
            .expect("event payloads");
    rows.join("\n")
}

#[tokio::test]
async fn proposal_lifecycle_supersede_chain_history_events_audit_and_provider() {
    let Some(db) = migrated_test_db_or_skip(
        "proposal_lifecycle_supersede_chain_history_events_audit_and_provider",
    )
    .await
    else {
        return;
    };
    let pool = db.pool();
    let account = seed_account(pool, "proposer@example.test", "member").await;
    let project = seed_project(pool, "knowledge-lifecycle", account).await;
    let service = KnowledgeService::new(pool.clone());
    let provider = ActiveKnowledgeProvider::new(pool.clone());
    let now = OffsetDateTime::from_unix_timestamp(1_800_000_000).expect("timestamp");

    let first = service
        .propose(
            &proposal_context(project, account, now),
            &draft(
                CoreScope::Project,
                Some("code-style"),
                "Code style v1",
                BODY_TEXT,
            ),
        )
        .await
        .expect("propose v1");
    let WriteOutcome::Applied(first_view) = first else {
        panic!("expected applied proposal");
    };
    assert_eq!(first_view.status, KnowledgeDocumentStatus::Proposed);
    assert_eq!(first_view.version, 1);
    assert_eq!(first_view.revision, 1);
    assert_eq!(first_view.body, BODY_TEXT);
    assert_eq!(first_view.citations.len(), 1);
    assert_eq!(first_view.citations[0].reference, TASK_ID_FIXTURE);
    assert!(first_view.approved_by.is_none());
    assert!(first_view.approved_at.is_none());
    assert_eq!(count_events(pool, project, "knowledge.proposed").await, 1);
    assert_eq!(count_audit(pool, project, "knowledge.proposed").await, 1);

    // Proposed rows are never returned by the active slice/provider.
    let slice = provider
        .load_slice(project, Some("programmer"))
        .await
        .expect("empty slice");
    assert_eq!(slice.documents.len(), 0);

    let first_id = first_view.id.as_uuid();
    let approved = service
        .approve(&DecisionContext {
            expected_revision: Some(1),
            note: Some("Reviewed and approved".to_owned()),
            ..decision_context(project, first_id, account, now + time::Duration::seconds(1))
        })
        .await
        .expect("approve v1");
    let WriteOutcome::Applied(first_active) = approved else {
        panic!("expected applied approval");
    };
    assert_eq!(first_active.status, KnowledgeDocumentStatus::Active);
    assert_eq!(first_active.version, 1);
    assert_eq!(first_active.revision, 2);
    assert_eq!(
        first_active
            .approved_by
            .map(atrium_contracts::AccountId::as_uuid),
        Some(account)
    );
    assert!(first_active.approved_at.is_some());
    assert_eq!(count_events(pool, project, "knowledge.approved").await, 1);
    assert_eq!(count_audit(pool, project, "knowledge.approved").await, 1);

    let slice = provider
        .load_slice(project, Some("programmer"))
        .await
        .expect("slice after approval");
    assert_eq!(slice.documents.len(), 1);
    assert_eq!(slice.documents[0].document_id, first_id.to_string());
    assert_eq!(slice.documents[0].citations.len(), 1);
    assert!(!slice.truncated);

    // Second version with same stable key supersedes the first atomically.
    let second = service
        .propose(
            &proposal_context(project, account, now + time::Duration::seconds(2)),
            &draft(
                CoreScope::Project,
                Some("code-style"),
                "Code style v2",
                "Second body content",
            ),
        )
        .await
        .expect("propose v2");
    let WriteOutcome::Applied(second_view) = second else {
        panic!("expected applied second proposal");
    };
    let second_id = second_view.id.as_uuid();
    let approved_second = service
        .approve(&decision_context(
            project,
            second_id,
            account,
            now + time::Duration::seconds(3),
        ))
        .await
        .expect("approve v2");
    let WriteOutcome::Applied(second_active) = approved_second else {
        panic!("expected applied second approval");
    };
    assert_eq!(second_active.status, KnowledgeDocumentStatus::Active);
    assert_eq!(second_active.version, 2);
    assert_eq!(
        second_active
            .supersedes_id
            .map(atrium_contracts::KnowledgeDocumentId::as_uuid),
        Some(first_id)
    );
    assert_eq!(second_active.revision, 2);

    let first_reloaded = service
        .get(project, first_id, account, true)
        .await
        .expect("load superseded v1");
    assert_eq!(first_reloaded.status, DocumentStatus::Superseded);
    assert_eq!(first_reloaded.superseded_by, Some(second_id));

    let active_count: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM knowledge_documents \
         WHERE project_id = $1 AND stable_key = 'code-style' AND status = 'active'",
    )
    .bind(project)
    .fetch_one(pool)
    .await
    .expect("count active");
    assert_eq!(active_count, 1);

    let slice = provider
        .load_slice(project, Some("programmer"))
        .await
        .expect("slice after supersede");
    assert_eq!(slice.documents.len(), 1);
    assert_eq!(slice.documents[0].title, "Code style v2");
    assert_eq!(slice.documents[0].body, "Second body content");

    assert_eq!(count_events(pool, project, "knowledge.approved").await, 2);
    assert_eq!(count_events(pool, project, "knowledge.superseded").await, 1);
    assert_eq!(count_audit(pool, project, "knowledge.superseded").await, 1);

    let history = service
        .history(project, second_id, account, true)
        .await
        .expect("history chain");
    assert_eq!(history.versions.len(), 2);
    assert_eq!(history.versions[0].id, first_id);
    assert_eq!(history.versions[1].id, second_id);
    let actions: Vec<String> = history
        .history
        .iter()
        .map(|entry| entry.action.clone())
        .collect();
    assert_eq!(
        actions,
        ["proposed", "approved", "proposed", "superseded", "approved"]
    );

    // Re-approving a superseded document is a conflict; rejecting active is a conflict.
    let reapprove = service
        .approve(&decision_context(
            project,
            first_id,
            account,
            now + time::Duration::seconds(4),
        ))
        .await;
    assert!(matches!(reapprove, Err(KnowledgeServiceError::Conflict(_))));
    let reject_active = service
        .reject(&decision_context(
            project,
            second_id,
            account,
            now + time::Duration::seconds(4),
        ))
        .await;
    assert!(matches!(
        reject_active,
        Err(KnowledgeServiceError::Conflict(_))
    ));

    // Audit and event payloads must never contain content bodies.
    let audit_text = audit_metadata_text(pool, project).await;
    let event_text = event_payload_text(pool, project).await;
    assert!(!audit_text.contains(BODY_TEXT));
    assert!(!audit_text.contains("Second body content"));
    assert!(!event_text.contains(BODY_TEXT));
    assert!(!event_text.contains("Second body content"));

    db.cleanup().await.expect("cleanup");
}

#[tokio::test]
async fn reject_lifecycle_visibility_and_list_filters() {
    let Some(db) = migrated_test_db_or_skip("reject_lifecycle_visibility_and_list_filters").await
    else {
        return;
    };
    let pool = db.pool();
    let proposer = seed_account(pool, "reject-proposer@example.test", "member").await;
    let other = seed_account(pool, "reject-other@example.test", "member").await;
    let project = seed_project(pool, "knowledge-reject", proposer).await;
    let service = KnowledgeService::new(pool.clone());
    let now = OffsetDateTime::from_unix_timestamp(1_800_000_000).expect("timestamp");

    let proposed = service
        .propose(
            &proposal_context(project, proposer, now),
            &draft(
                CoreScope::Role,
                None,
                "Programmer tip",
                "Prefer small focused commits.",
            ),
        )
        .await
        .expect("propose");
    let WriteOutcome::Applied(proposed_view) = proposed else {
        panic!("expected applied");
    };
    let id = proposed_view.id.as_uuid();

    // Non-manager other account cannot read the pending proposal; proposer can.
    assert!(matches!(
        service.get(project, id, other, false).await,
        Err(KnowledgeServiceError::NotFound)
    ));
    assert!(service.get(project, id, proposer, false).await.is_ok());

    let rejected = service
        .reject(&DecisionContext {
            note: Some("Not ready yet".to_owned()),
            ..decision_context(project, id, proposer, now + time::Duration::seconds(1))
        })
        .await
        .expect("reject");
    let WriteOutcome::Applied(rejected_view) = rejected else {
        panic!("expected applied rejection");
    };
    assert_eq!(rejected_view.status, KnowledgeDocumentStatus::Rejected);
    assert_eq!(rejected_view.revision, 2);
    assert_eq!(
        rejected_view.decision_note.as_deref(),
        Some("Not ready yet")
    );
    assert_eq!(
        rejected_view
            .rejected_by
            .map(atrium_contracts::AccountId::as_uuid),
        Some(proposer)
    );
    assert!(rejected_view.rejected_at.is_some());
    assert!(rejected_view.approved_at.is_none());
    assert_eq!(count_events(pool, project, "knowledge.rejected").await, 1);
    assert_eq!(count_audit(pool, project, "knowledge.rejected").await, 1);

    assert!(matches!(
        service
            .approve(&decision_context(project, id, proposer, now))
            .await,
        Err(KnowledgeServiceError::Conflict(_))
    ));

    // Visibility: proposer and manager see rejected rows; other non-manager members do not.
    assert!(service.get(project, id, proposer, false).await.is_ok());
    assert!(matches!(
        service.get(project, id, other, false).await,
        Err(KnowledgeServiceError::NotFound)
    ));
    assert!(service.get(project, id, other, true).await.is_ok());

    let default_page = service
        .list(&ListKnowledgeFilter {
            team_id: None,
            project_id: project,
            account_id: proposer,
            manager_view: false,
            statuses: Vec::new(),
            scope: None,
            role_key: None,
            stable_key: None,
            limit: 50,
            cursor: None,
        })
        .await
        .expect("default list");
    assert!(default_page.items.is_empty(), "default list is Active only");

    let proposer_page = service
        .list(&ListKnowledgeFilter {
            team_id: None,
            project_id: project,
            account_id: proposer,
            manager_view: false,
            statuses: vec![DocumentStatus::Rejected],
            scope: Some(CoreScope::Role),
            role_key: Some("programmer".to_owned()),
            stable_key: None,
            limit: 50,
            cursor: None,
        })
        .await
        .expect("proposer filter");
    assert_eq!(proposer_page.items.len(), 1);
    assert_eq!(proposer_page.items[0].id, id);

    let other_page = service
        .list(&ListKnowledgeFilter {
            team_id: None,
            project_id: project,
            account_id: other,
            manager_view: false,
            statuses: vec![DocumentStatus::Proposed, DocumentStatus::Rejected],
            scope: None,
            role_key: None,
            stable_key: None,
            limit: 50,
            cursor: None,
        })
        .await
        .expect("other filter");
    assert!(other_page.items.is_empty());

    let manager_page = service
        .list(&ListKnowledgeFilter {
            team_id: None,
            project_id: project,
            account_id: other,
            manager_view: true,
            statuses: vec![DocumentStatus::Rejected],
            scope: None,
            role_key: None,
            stable_key: None,
            limit: 50,
            cursor: None,
        })
        .await
        .expect("manager filter");
    assert_eq!(manager_page.items.len(), 1);

    db.cleanup().await.expect("cleanup");
}

#[tokio::test]
async fn concurrent_approvals_serialize_one_winner_and_no_lost_history() {
    let Some(db) =
        migrated_test_db_or_skip("concurrent_approvals_serialize_one_winner_and_no_lost_history")
            .await
    else {
        return;
    };
    let pool = db.pool();
    let account = seed_account(pool, "race@example.test", "member").await;
    let project = seed_project(pool, "knowledge-race", account).await;
    let service = KnowledgeService::new(pool.clone());
    let now = OffsetDateTime::from_unix_timestamp(1_800_000_000).expect("timestamp");

    // Same proposal approved concurrently: exactly one winner.
    let proposed = service
        .propose(
            &proposal_context(project, account, now),
            &draft(CoreScope::Project, Some("race-key"), "Race", "Race body"),
        )
        .await
        .expect("propose");
    let WriteOutcome::Applied(view) = proposed else {
        panic!("expected applied");
    };
    let doc_id = view.id.as_uuid();
    let first_service = service.clone();
    let second_service = service.clone();
    let first_ctx = decision_context(project, doc_id, account, now + Duration::milliseconds(10));
    let second_ctx = decision_context(project, doc_id, account, now + Duration::milliseconds(20));
    let (first, second) = tokio::join!(
        first_service.approve(&first_ctx),
        second_service.approve(&second_ctx)
    );
    let successes = [first.is_ok(), second.is_ok()]
        .into_iter()
        .filter(|ok| *ok)
        .count();
    assert_eq!(successes, 1, "exactly one concurrent approval must win");
    let loser = if first.is_err() { &first } else { &second };
    assert!(matches!(
        loser,
        Err(KnowledgeServiceError::Conflict(_) | KnowledgeServiceError::RevisionConflict { .. })
    ));
    let active: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM knowledge_documents WHERE id = $1 AND status = 'active'",
    )
    .bind(doc_id)
    .fetch_one(pool)
    .await
    .expect("count active");
    assert_eq!(active, 1);
    let approved_history: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM knowledge_document_history WHERE document_id = $1 AND action = 'approved'",
    )
    .bind(doc_id)
    .fetch_one(pool)
    .await
    .expect("approved history");
    assert_eq!(approved_history, 1);
    assert_eq!(count_events(pool, project, "knowledge.approved").await, 1);

    // Two proposals with the same stable key approved concurrently serialize into a clean chain.
    let one = service
        .propose(
            &proposal_context(project, account, now + Duration::seconds(1)),
            &draft(
                CoreScope::Project,
                Some("chain-key"),
                "Chain one",
                "Chain one body",
            ),
        )
        .await
        .expect("propose one");
    let two = service
        .propose(
            &proposal_context(project, account, now + Duration::seconds(2)),
            &draft(
                CoreScope::Project,
                Some("chain-key"),
                "Chain two",
                "Chain two body",
            ),
        )
        .await
        .expect("propose two");
    let (one_id, two_id) = match (one, two) {
        (WriteOutcome::Applied(a), WriteOutcome::Applied(b)) => (a.id.as_uuid(), b.id.as_uuid()),
        _ => panic!("expected applied proposals"),
    };
    let s1 = service.clone();
    let s2 = service.clone();
    let c1 = decision_context(project, one_id, account, now + Duration::seconds(3));
    let c2 = decision_context(project, two_id, account, now + Duration::seconds(4));
    let (r1, r2) = tokio::join!(s1.approve(&c1), s2.approve(&c2));
    assert!(r1.is_ok(), "first chain approval failed");
    assert!(r2.is_ok(), "second chain approval failed");
    let active_chain: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM knowledge_documents WHERE project_id = $1 AND stable_key = 'chain-key' AND status = 'active'",
    )
    .bind(project)
    .fetch_one(pool)
    .await
    .expect("active chain count");
    assert_eq!(active_chain, 1);
    let chain: Vec<(String, i32, Option<Uuid>, Option<Uuid>)> = sqlx::query_as(
        "SELECT status, version, supersedes_id, superseded_by FROM knowledge_documents \
         WHERE project_id = $1 AND stable_key = 'chain-key' ORDER BY version ASC",
    )
    .bind(project)
    .fetch_all(pool)
    .await
    .expect("chain rows");
    assert_eq!(chain.len(), 2);
    let active_row = chain
        .iter()
        .find(|row| row.0 == "active")
        .expect("active row");
    let superseded_row = chain
        .iter()
        .find(|row| row.0 == "superseded")
        .expect("superseded row");
    assert_eq!(active_row.1, 2);
    assert_eq!(superseded_row.1, 1);
    assert_eq!(active_row.3, None);
    assert!(active_row.2.is_some());
    assert!(superseded_row.2.is_none());
    assert!(superseded_row.3.is_some());
    let active_id = if active_row.2 == Some(one_id) {
        two_id
    } else {
        one_id
    };
    assert!(matches!(active_id, id if id == one_id || id == two_id));
    assert_ne!(active_row.2, Some(active_id));
    let active_supersedes: (Option<Uuid>,) =
        sqlx::query_as("SELECT supersedes_id FROM knowledge_documents WHERE id = $1")
            .bind(active_id)
            .fetch_one(pool)
            .await
            .expect("supersedes pointer");
    let superseded_id = active_supersedes.0.expect("superseded predecessor");
    let superseded_by: (Option<Uuid>,) =
        sqlx::query_as("SELECT superseded_by FROM knowledge_documents WHERE id = $1")
            .bind(superseded_id)
            .fetch_one(pool)
            .await
            .expect("superseded_by pointer");
    assert_eq!(superseded_by.0, Some(active_id));

    db.cleanup().await.expect("cleanup");
}

#[tokio::test]
async fn project_isolation_active_only_and_pagination() {
    let Some(db) = migrated_test_db_or_skip("project_isolation_active_only_and_pagination").await
    else {
        return;
    };
    let pool = db.pool();
    let account = seed_account(pool, "isolation@example.test", "member").await;
    let other = seed_account(pool, "isolation-other@example.test", "member").await;
    let project_a = seed_project(pool, "knowledge-isolation-a", account).await;
    let project_b = seed_project(pool, "knowledge-isolation-b", account).await;
    let service = KnowledgeService::new(pool.clone());
    let provider = ActiveKnowledgeProvider::new(pool.clone());
    let now = OffsetDateTime::from_unix_timestamp(1_800_000_000).expect("timestamp");

    let mut active_ids = Vec::new();
    for (index, title) in ["Alpha", "Beta", "Gamma"].iter().enumerate() {
        let offset = i64::try_from(index).expect("index fits in i64");
        let proposed = service
            .propose(
                &proposal_context(project_a, account, now + Duration::seconds(offset)),
                &draft(
                    CoreScope::Project,
                    Some(&format!("key-{index}")),
                    title,
                    &format!("Body for {title}"),
                ),
            )
            .await
            .expect("propose");
        let WriteOutcome::Applied(view) = proposed else {
            panic!("expected applied");
        };
        let id = view.id.as_uuid();
        service
            .approve(&decision_context(
                project_a,
                id,
                account,
                now + Duration::seconds(10 + offset),
            ))
            .await
            .expect("approve");
        active_ids.push(id);
    }
    let pending = service
        .propose(
            &proposal_context(project_a, account, now + Duration::seconds(20)),
            &draft(
                CoreScope::Project,
                Some("pending-key"),
                "Pending",
                "Pending body",
            ),
        )
        .await
        .expect("propose pending");
    let WriteOutcome::Applied(pending_view) = pending else {
        panic!("expected applied");
    };
    let pending_id = pending_view.id.as_uuid();

    let provider_a = provider
        .load_slice(project_a, None)
        .await
        .expect("provider A");
    assert_eq!(provider_a.documents.len(), 3);
    assert!(
        provider_a
            .documents
            .iter()
            .all(|doc| doc.document_id != pending_id.to_string())
    );
    let provider_b = provider
        .load_slice(project_b, None)
        .await
        .expect("provider B");
    assert_eq!(provider_b.documents.len(), 0);

    assert!(matches!(
        service.get(project_b, active_ids[0], account, true).await,
        Err(KnowledgeServiceError::NotFound)
    ));
    assert!(matches!(
        service
            .history(project_b, active_ids[0], account, true)
            .await,
        Err(KnowledgeServiceError::NotFound)
    ));
    assert!(matches!(
        service.get(project_a, pending_id, other, false).await,
        Err(KnowledgeServiceError::NotFound)
    ));
    assert!(
        service
            .get(project_a, active_ids[0], other, false)
            .await
            .is_ok()
    );

    // Keyset pagination default newest-first (active rows only).
    let page_one = service
        .list(&ListKnowledgeFilter {
            team_id: None,
            project_id: project_a,
            account_id: account,
            manager_view: true,
            statuses: Vec::new(),
            scope: None,
            role_key: None,
            stable_key: None,
            limit: 2,
            cursor: None,
        })
        .await
        .expect("page one");
    assert_eq!(page_one.items.len(), 2);
    assert!(page_one.next_cursor.is_some());
    let page_two = service
        .list(&ListKnowledgeFilter {
            team_id: None,
            project_id: project_a,
            account_id: account,
            manager_view: true,
            statuses: Vec::new(),
            scope: None,
            role_key: None,
            stable_key: None,
            limit: 2,
            cursor: page_one.next_cursor,
        })
        .await
        .expect("page two");
    assert_eq!(page_two.items.len(), 1);
    assert!(page_two.next_cursor.is_none());
    let mut seen: Vec<Uuid> = page_one
        .items
        .iter()
        .chain(page_two.items.iter())
        .map(|record| record.id)
        .collect();
    seen.sort_unstable();
    let mut expected = active_ids.clone();
    expected.sort_unstable();
    assert_eq!(seen, expected);

    let filtered = service
        .list(&ListKnowledgeFilter {
            team_id: None,
            project_id: project_a,
            account_id: account,
            manager_view: true,
            statuses: vec![DocumentStatus::Active],
            scope: Some(CoreScope::Project),
            role_key: None,
            stable_key: Some("key-1".to_owned()),
            limit: 50,
            cursor: None,
        })
        .await
        .expect("filtered list");
    assert_eq!(filtered.items.len(), 1);
    assert_eq!(filtered.items[0].stable_key.as_deref(), Some("key-1"));

    db.cleanup().await.expect("cleanup");
}

#[tokio::test]
async fn validation_caps_secrets_reserved_keys_revision_and_archived_projects() {
    let Some(db) = migrated_test_db_or_skip(
        "validation_caps_secrets_reserved_keys_revision_and_archived_projects",
    )
    .await
    else {
        return;
    };
    let pool = db.pool();
    let account = seed_account(pool, "validation@example.test", "member").await;
    let project = seed_project(pool, "knowledge-validation", account).await;
    let service = KnowledgeService::new(pool.clone());
    let now = OffsetDateTime::from_unix_timestamp(1_800_000_000).expect("timestamp");

    // Secret content is rejected with a typed error and nothing is persisted or audited.
    let secret_body = format!("Never store {FAKE_SECRET} here");
    let secret_result = service
        .propose(
            &proposal_context(project, account, now),
            &draft(CoreScope::Project, None, "Secret", &secret_body),
        )
        .await;
    let Err(KnowledgeServiceError::Validation(errors)) = secret_result else {
        panic!("expected secret validation error");
    };
    assert!(errors.iter().any(KnowledgeError::is_secret));
    for error in &errors {
        assert!(!error.message().contains(FAKE_SECRET));
    }
    let count: i64 = sqlx::query_scalar("SELECT count(*) FROM knowledge_documents")
        .fetch_one(pool)
        .await
        .expect("count docs");
    assert_eq!(count, 0);
    assert_eq!(count_audit(pool, project, "knowledge.proposed").await, 0);
    let all_audit: i64 = sqlx::query_scalar("SELECT count(*) FROM audit_events")
        .fetch_one(pool)
        .await
        .expect("count audit");
    assert_eq!(all_audit, 0);

    // Oversized body, reserved curator key and invalid citations are validation failures.
    let oversized = "x".repeat(KnowledgeCaps::default().max_body_bytes + 1);
    let result = service
        .propose(
            &proposal_context(project, account, now),
            &draft(CoreScope::Project, None, "Big", &oversized),
        )
        .await;
    assert!(matches!(
        result,
        Err(KnowledgeServiceError::Validation(errors)) if errors.contains(&KnowledgeError::BodyTooLong { max_bytes: 8192 })
    ));

    let reserved = service
        .propose(
            &proposal_context(project, account, now),
            &draft(
                CoreScope::Project,
                Some("project-guidelines"),
                "Reserved",
                "General path cannot write curated keys.",
            ),
        )
        .await;
    assert!(matches!(
        reserved,
        Err(KnowledgeServiceError::Validation(errors)) if errors.contains(&KnowledgeError::ReservedCuratorKey)
    ));

    let mut invalid_citation = draft(CoreScope::Project, None, "Citation", "Citation body");
    invalid_citation.citations = vec![KnowledgeCitation {
        kind: CitationKind::Url,
        reference: "http://insecure.example.test/path".to_owned(),
        label: None,
    }];
    assert!(matches!(
        service
            .propose(&proposal_context(project, account, now), &invalid_citation)
            .await,
        Err(KnowledgeServiceError::Validation(_))
    ));

    // Exact multibyte cap accepted; content bytes counted in UTF-8 bytes.
    let multibyte = draft(
        CoreScope::Project,
        None,
        &"ě".repeat(100),
        &"ě".repeat(4096),
    );
    let proposed = service
        .propose(&proposal_context(project, account, now), &multibyte)
        .await
        .expect("propose exact multibyte cap");
    let WriteOutcome::Applied(view) = proposed else {
        panic!("expected applied");
    };
    assert_eq!(
        view.content_bytes,
        200 + u64::try_from("Short summary".len()).expect("len") + 8192
    );
    let doc_id = view.id.as_uuid();

    // Revision mismatch rejected without mutating state.
    let stale = service
        .approve(&DecisionContext {
            expected_revision: Some(99),
            ..decision_context(project, doc_id, account, now + Duration::seconds(1))
        })
        .await;
    assert!(matches!(
        stale,
        Err(KnowledgeServiceError::RevisionConflict { current: 1 })
    ));
    let unchanged = service
        .get(project, doc_id, account, true)
        .await
        .expect("reload");
    assert_eq!(unchanged.status, DocumentStatus::Proposed);
    assert_eq!(unchanged.revision, 1);

    // Secret rejection note is a typed validation error and leaves the proposal unchanged.
    let secret_note = service
        .reject(&DecisionContext {
            note: Some(format!("leaked {FAKE_SECRET}")),
            ..decision_context(project, doc_id, account, now + Duration::seconds(2))
        })
        .await;
    assert!(matches!(
        secret_note,
        Err(KnowledgeServiceError::Core(error)) if error.is_secret()
    ));
    let still_proposed = service
        .get(project, doc_id, account, true)
        .await
        .expect("still proposed");
    assert_eq!(still_proposed.status, DocumentStatus::Proposed);
    assert_eq!(count_audit(pool, project, "knowledge.rejected").await, 0);

    // Archived projects reject mutations but remain readable.
    sqlx::query("UPDATE projects SET status = 'archived', archived_at = now() WHERE id = $1")
        .bind(project)
        .execute(pool)
        .await
        .expect("archive project");
    let archived_propose = service
        .propose(
            &proposal_context(project, account, now + Duration::seconds(3)),
            &draft(CoreScope::Project, None, "Archived", "Should fail"),
        )
        .await;
    assert!(matches!(
        archived_propose,
        Err(KnowledgeServiceError::Archived)
    ));
    let archived_approve = service
        .approve(&decision_context(
            project,
            doc_id,
            account,
            now + Duration::seconds(4),
        ))
        .await;
    assert!(matches!(
        archived_approve,
        Err(KnowledgeServiceError::Archived)
    ));
    assert!(service.get(project, doc_id, account, true).await.is_ok());
    let page = service
        .list(&ListKnowledgeFilter {
            team_id: None,
            project_id: project,
            account_id: account,
            manager_view: true,
            statuses: vec![DocumentStatus::Proposed],
            scope: None,
            role_key: None,
            stable_key: None,
            limit: 50,
            cursor: None,
        })
        .await
        .expect("archived list readable");
    assert_eq!(page.items.len(), 1);

    db.cleanup().await.expect("cleanup");
}

#[tokio::test]
async fn idempotency_replays_same_payload_and_rejects_different_payload() {
    let Some(db) =
        migrated_test_db_or_skip("idempotency_replays_same_payload_and_rejects_different_payload")
            .await
    else {
        return;
    };
    let pool = db.pool();
    let account = seed_account(pool, "idem@example.test", "member").await;
    let project = seed_project(pool, "knowledge-idem", account).await;
    let service = KnowledgeService::new(pool.clone());
    let now = OffsetDateTime::from_unix_timestamp(1_800_000_000).expect("timestamp");

    let route = format!("POST /api/v1/projects/{project}/knowledge/proposals");
    let request_hash = request_fingerprint(&[route.as_bytes(), b"payload-1"]);
    let idempotency = IdempotencyContext {
        actor_key: format!("user:{account}"),
        route: route.clone(),
        key: "propose-1".to_owned(),
        request_hash: request_hash.clone(),
    };
    let body = draft(
        CoreScope::Project,
        Some("idem-key"),
        "Idem",
        "Idempotent body",
    );
    let context = ProposalContext {
        idempotency: Some(idempotency.clone()),
        ..proposal_context(project, account, now)
    };
    let first = service
        .propose(&context, &body)
        .await
        .expect("first propose");
    let WriteOutcome::Applied(first_view) = first else {
        panic!("expected applied");
    };
    let second = service
        .propose(&context, &body)
        .await
        .expect("replayed propose");
    let WriteOutcome::Replayed {
        status,
        body: replayed,
    } = second
    else {
        panic!("expected replay");
    };
    assert_eq!(status, 200);
    assert_eq!(
        replayed,
        serde_json::to_value(&first_view).expect("view json")
    );
    let docs: i64 = sqlx::query_scalar("SELECT count(*) FROM knowledge_documents")
        .fetch_one(pool)
        .await
        .expect("count docs");
    assert_eq!(docs, 1);
    assert_eq!(count_events(pool, project, "knowledge.proposed").await, 1);
    assert_eq!(count_audit(pool, project, "knowledge.proposed").await, 1);

    // Same key with a different request fingerprint is an idempotency conflict.
    let conflicting = ProposalContext {
        idempotency: Some(IdempotencyContext {
            request_hash: request_fingerprint(&[route.as_bytes(), b"payload-2"]),
            ..idempotency.clone()
        }),
        ..proposal_context(project, account, now)
    };
    let conflict = service
        .propose(
            &conflicting,
            &draft(
                CoreScope::Project,
                Some("idem-key"),
                "Other",
                "Different body",
            ),
        )
        .await;
    assert!(matches!(
        conflict,
        Err(KnowledgeServiceError::IdempotencyConflict)
    ));
    let docs: i64 = sqlx::query_scalar("SELECT count(*) FROM knowledge_documents")
        .fetch_one(pool)
        .await
        .expect("count docs after conflict");
    assert_eq!(docs, 1);

    // Approval replay returns the original response body and does not approve twice.
    let doc_id = first_view.id.as_uuid();
    let approve_route = format!("POST /api/v1/projects/{project}/knowledge/{doc_id}/approve");
    let approve_hash = request_fingerprint(&[approve_route.as_bytes(), b"{}"]);
    let approve_ctx = DecisionContext {
        idempotency: Some(IdempotencyContext {
            actor_key: format!("user:{account}"),
            route: approve_route.clone(),
            key: "approve-1".to_owned(),
            request_hash: approve_hash.clone(),
        }),
        ..decision_context(project, doc_id, account, now + Duration::seconds(1))
    };
    let approved = service.approve(&approve_ctx).await.expect("approve");
    let WriteOutcome::Applied(approved_view) = approved else {
        panic!("expected applied approval");
    };
    assert_eq!(approved_view.status, KnowledgeDocumentStatus::Active);
    let replay = service.approve(&approve_ctx).await.expect("approve replay");
    let WriteOutcome::Replayed {
        status,
        body: replayed,
    } = replay
    else {
        panic!("expected approval replay");
    };
    assert_eq!(status, 200);
    assert_eq!(
        replayed,
        serde_json::to_value(&approved_view).expect("view json")
    );
    let approved_history: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM knowledge_document_history WHERE document_id = $1 AND action = 'approved'",
    )
    .bind(doc_id)
    .fetch_one(pool)
    .await
    .expect("history count");
    assert_eq!(approved_history, 1);

    let conflict_ctx = DecisionContext {
        idempotency: Some(IdempotencyContext {
            request_hash: request_fingerprint(&[approve_route.as_bytes(), b"{\"note\":\"x\"}"]),
            ..approve_ctx.idempotency.clone().expect("idempotency")
        }),
        ..approve_ctx.clone()
    };
    let conflict = service.approve(&conflict_ctx).await;
    assert!(matches!(
        conflict,
        Err(KnowledgeServiceError::IdempotencyConflict)
    ));

    let _ = replayed;
    db.cleanup().await.expect("cleanup");
}
