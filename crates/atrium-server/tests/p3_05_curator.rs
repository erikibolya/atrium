//! P3-05 trusted auto-curator end-to-end tests against real PostgreSQL: allowlisted guidelines
//! for project plus five canonical roles (including designer and qa), supersede history/version rows,
//! audit/events, caps/secret scanning, arbitrary key rejection, idempotency and concurrency
//! serialization.

#![allow(clippy::too_many_lines)]

mod support;

use atrium_contracts::knowledge::KnowledgeDocumentOrigin;
use atrium_core::knowledge::{
    CURATOR_GUIDELINES, CitationKind, DocumentStatus, KnowledgeCitation, KnowledgeError,
    KnowledgeScope as CoreScope,
};
use atrium_server::knowledge::{
    ActiveKnowledgeProvider, CuratorError, CuratorService, CuratorWriteInput, CuratorWriteOutcome,
    KnowledgeRequestMeta, KnowledgeService,
};
use atrium_server::tokens::hash_token;
use sqlx::PgPool;
use time::{Duration, OffsetDateTime};
use uuid::Uuid;

use support::db::migrated_test_db_or_skip;

const PROJECT_ID_FIXTURE: &str = "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e00";
const FAKE_SECRET: &str = "atr_pat_TEST_0123456789abcdefghijklmnopqrstuvwxyz";

async fn seed_account(pool: &PgPool, email: &str, role: &str) -> Uuid {
    let id = Uuid::now_v7();
    let hash = hash_token("TEST_P305_Password!Value");
    sqlx::query(
        "INSERT INTO accounts (id, email, display_name, password_hash, global_role, status) \
         VALUES ($1, $2, 'Curator User', $3, $4, 'active')",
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

fn guideline_input(
    project_id: Uuid,
    stable_key: &str,
    body: &str,
    now: OffsetDateTime,
) -> CuratorWriteInput {
    let guideline = CURATOR_GUIDELINES
        .iter()
        .find(|guideline| guideline.stable_key == stable_key)
        .expect("allowlisted guideline");
    CuratorWriteInput {
        project_id,
        stable_key: stable_key.to_owned(),
        title: guideline.title.to_owned(),
        summary: Some(format!("{} summary", guideline.title)),
        body: body.to_owned(),
        citations: vec![KnowledgeCitation {
            kind: CitationKind::Project,
            reference: PROJECT_ID_FIXTURE.to_owned(),
            label: Some("Project".to_owned()),
        }],
        actor: "orchestrator".to_owned(),
        source: "auto_curator".to_owned(),
        idempotency_key: None,
        now,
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

async fn all_knowledge_text(pool: &PgPool) -> String {
    let mut parts = Vec::new();
    let docs: Vec<String> = sqlx::query_scalar(
        "SELECT coalesce(title,'') || ' ' || coalesce(summary,'') || ' ' || body || ' ' || \
                citations::text || ' ' || coalesce(curation_provenance::text,'') || ' ' || content_hash \
         FROM knowledge_documents",
    )
    .fetch_all(pool)
    .await
    .expect("document text");
    parts.extend(docs);
    let history: Vec<String> = sqlx::query_scalar(
        "SELECT provenance::text || ' ' || coalesce(note,'') FROM knowledge_document_history",
    )
    .fetch_all(pool)
    .await
    .expect("history text");
    parts.extend(history);
    let audit: Vec<String> = sqlx::query_scalar("SELECT metadata::text FROM audit_events")
        .fetch_all(pool)
        .await
        .expect("audit text");
    parts.extend(audit);
    let events: Vec<String> = sqlx::query_scalar("SELECT payload::text FROM events")
        .fetch_all(pool)
        .await
        .expect("event text");
    parts.extend(events);
    parts.join("\n")
}

#[tokio::test]
async fn curator_maintains_allowlisted_guidelines_with_history_events_audit_and_provider() {
    let Some(db) = migrated_test_db_or_skip(
        "curator_maintains_allowlisted_guidelines_with_history_events_audit_and_provider",
    )
    .await
    else {
        return;
    };
    let pool = db.pool();
    let account = seed_account(pool, "curator@example.test", "member").await;
    let project = seed_project(pool, "knowledge-curator", account).await;
    let curator = CuratorService::new(pool.clone());
    let provider = ActiveKnowledgeProvider::new(pool.clone());
    let service = KnowledgeService::new(pool.clone());
    let now = OffsetDateTime::from_unix_timestamp(1_800_000_000).expect("timestamp");

    let mut active_ids = Vec::new();
    let mut superseded_ids = Vec::new();
    for (index, guideline) in CURATOR_GUIDELINES.iter().enumerate() {
        let input = guideline_input(
            project,
            guideline.stable_key,
            &format!("Body for {}", guideline.stable_key),
            now + Duration::seconds(i64::try_from(index).expect("index fits")),
        );
        let outcome = curator.apply(&input).await.expect("create guideline");
        let CuratorWriteOutcome::Created { document } = outcome else {
            panic!("expected created outcome for {}", guideline.stable_key);
        };
        assert_eq!(document.origin, "curator");
        assert_eq!(document.status, DocumentStatus::Active);
        assert_eq!(document.stable_key.as_deref(), Some(guideline.stable_key));
        assert_eq!(document.scope, guideline.scope);
        assert_eq!(document.role_key.as_deref(), guideline.role_key);
        assert_eq!(document.version, 1);
        assert!(document.created_by.is_none());
        assert!(document.approved_at.is_some());
        assert!(document.approved_by.is_none());
        let provenance = document
            .curation_provenance
            .as_ref()
            .expect("curation provenance");
        assert_eq!(provenance["actor"], "orchestrator");
        assert_eq!(provenance["source"], "auto_curator");
        let view = document.to_view().expect("view");
        assert_eq!(view.origin, KnowledgeDocumentOrigin::Curator);
        active_ids.push(document.id);
    }

    // Active slices select project + matching role only, ordered role before project.
    let programmer_slice = provider
        .load_slice(project, Some("programmer"))
        .await
        .expect("programmer slice");
    assert_eq!(programmer_slice.documents.len(), 2);
    let programmer_ids: Vec<String> = programmer_slice
        .documents
        .iter()
        .map(|doc| doc.document_id.clone())
        .collect();
    let expected_programmer: Vec<String> =
        vec![active_ids[1].to_string(), active_ids[0].to_string()];
    assert_eq!(programmer_ids, expected_programmer);
    assert_eq!(programmer_slice.documents[0].scope, CoreScope::Role);
    assert_eq!(programmer_slice.documents[1].scope, CoreScope::Project);

    let reviewer_slice = provider
        .load_slice(project, Some("reviewer"))
        .await
        .expect("reviewer slice");
    assert_eq!(reviewer_slice.documents.len(), 2);
    assert!(
        reviewer_slice
            .documents
            .iter()
            .any(|doc| doc.document_id == active_ids[2].to_string())
    );

    let project_only = provider
        .load_slice(project, None)
        .await
        .expect("project slice");
    assert_eq!(project_only.documents.len(), 1);
    assert_eq!(
        project_only.documents[0].document_id,
        active_ids[0].to_string()
    );

    let all_ids: Vec<Uuid> = {
        let rows: Vec<Uuid> = sqlx::query_scalar(
            "SELECT id FROM knowledge_documents WHERE project_id = $1 AND status = 'active'",
        )
        .bind(project)
        .fetch_all(pool)
        .await
        .expect("active ids");
        rows
    };
    assert_eq!(all_ids.len(), 6);

    // Updating all allowlisted guidelines supersedes each previous active version with history/events.
    for (index, guideline) in CURATOR_GUIDELINES.iter().enumerate() {
        let input = guideline_input(
            project,
            guideline.stable_key,
            &format!("Updated body for {}", guideline.stable_key),
            now + Duration::seconds(10 + i64::try_from(index).expect("index fits")),
        );
        let outcome = curator.apply(&input).await.expect("update guideline");
        let CuratorWriteOutcome::Superseded {
            document,
            superseded_document_id,
        } = outcome
        else {
            panic!("expected superseded outcome for {}", guideline.stable_key);
        };
        assert_eq!(superseded_document_id, active_ids[index]);
        assert_eq!(document.version, 2);
        assert_eq!(document.supersedes_id, Some(active_ids[index]));
        let old = service
            .get(project, active_ids[index], account, true)
            .await
            .expect("old document");
        assert_eq!(old.status, DocumentStatus::Superseded);
        assert_eq!(old.superseded_by, Some(document.id));
        superseded_ids.push(active_ids[index]);

        let history = service
            .history(project, document.id, account, true)
            .await
            .expect("guideline history");
        assert_eq!(history.versions.len(), 2);
        assert_eq!(history.versions[0].id, active_ids[index]);
        assert_eq!(history.versions[1].id, document.id);
        assert_eq!(
            history
                .history
                .iter()
                .map(|entry| entry.action.as_str())
                .collect::<Vec<_>>(),
            ["curated", "superseded", "curated"]
        );
    }
    assert_eq!(superseded_ids.len(), 6);

    let docs: i64 = sqlx::query_scalar("SELECT count(*) FROM knowledge_documents")
        .fetch_one(pool)
        .await
        .expect("document count");
    assert_eq!(docs, 12, "6 superseded + 6 active versions");
    let active_count: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM knowledge_documents WHERE project_id = $1 AND status = 'active'",
    )
    .bind(project)
    .fetch_one(pool)
    .await
    .expect("active count");
    assert_eq!(active_count, 6);

    assert_eq!(count_events(pool, project, "knowledge.curated").await, 12);
    assert_eq!(count_events(pool, project, "knowledge.superseded").await, 6);
    assert_eq!(count_audit(pool, project, "knowledge.curated").await, 12);
    assert_eq!(count_audit(pool, project, "knowledge.superseded").await, 6);

    // Re-applying identical content is a no-op (no new version/event/audit).
    let unchanged = curator
        .apply(&guideline_input(
            project,
            "project-guidelines",
            "Updated body for project-guidelines",
            now + Duration::seconds(30),
        ))
        .await
        .expect("unchanged");
    let CuratorWriteOutcome::Unchanged { document } = unchanged else {
        panic!("expected unchanged");
    };
    assert_eq!(document.version, 2);
    let docs_after: i64 = sqlx::query_scalar("SELECT count(*) FROM knowledge_documents")
        .fetch_one(pool)
        .await
        .expect("docs after unchanged");
    assert_eq!(docs_after, 12);
    assert_eq!(count_events(pool, project, "knowledge.curated").await, 12);
    assert_eq!(count_audit(pool, project, "knowledge.curated").await, 12);

    // Audit/event metadata contains provenance but never guideline bodies.
    let audit_text: String = {
        let rows: Vec<String> =
            sqlx::query_scalar("SELECT metadata::text FROM audit_events WHERE project_id = $1")
                .bind(project)
                .fetch_all(pool)
                .await
                .expect("audit metadata");
        rows.join("\n")
    };
    let event_text: String = {
        let rows: Vec<String> =
            sqlx::query_scalar("SELECT payload::text FROM events WHERE project_id = $1")
                .bind(project)
                .fetch_all(pool)
                .await
                .expect("event payloads");
        rows.join("\n")
    };
    assert!(audit_text.contains("orchestrator"));
    assert!(audit_text.contains("auto_curator"));
    assert!(!audit_text.contains("Updated body for"));
    assert!(!event_text.contains("Updated body for"));
    assert!(event_text.contains("curator"));

    db.cleanup().await.expect("cleanup");
}

#[tokio::test]
async fn curator_rejects_arbitrary_keys_secrets_caps_and_archived_projects_with_audit() {
    let Some(db) = migrated_test_db_or_skip(
        "curator_rejects_arbitrary_keys_secrets_caps_and_archived_projects_with_audit",
    )
    .await
    else {
        return;
    };
    let pool = db.pool();
    let account = seed_account(pool, "curator-reject@example.test", "member").await;
    let project = seed_project(pool, "knowledge-curator-reject", account).await;
    let curator = CuratorService::new(pool.clone());
    let now = OffsetDateTime::from_unix_timestamp(1_800_000_000).expect("timestamp");

    let mut arbitrary = guideline_input(project, "project-guidelines", "valid body", now);
    arbitrary.stable_key = "custom-guidelines".to_owned();
    let error = curator.apply(&arbitrary).await.expect_err("arbitrary key");
    assert!(matches!(
        error,
        CuratorError::Validation(errors) if errors.contains(&KnowledgeError::CuratorKeyNotAllowed)
    ));
    let failure_audit: String = {
        let row: Option<String> = sqlx::query_scalar(
            "SELECT metadata::text FROM audit_events \
             WHERE project_id = $1 AND action = 'knowledge.curated' AND outcome = 'failure' \
             ORDER BY seq DESC LIMIT 1",
        )
        .bind(project)
        .fetch_optional(pool)
        .await
        .expect("failure audit");
        row.unwrap_or_default()
    };
    assert!(failure_audit.contains("curator_key_not_allowed"));
    assert!(!failure_audit.contains("custom-guidelines"));

    let mut secret = guideline_input(project, "project-guidelines", "valid", now);
    secret.body = format!("Do not store {FAKE_SECRET}");
    let error = curator.apply(&secret).await.expect_err("secret");
    assert!(matches!(
        error,
        CuratorError::Validation(errors) if errors.iter().any(KnowledgeError::is_secret)
    ));

    let mut oversized = guideline_input(project, "project-guidelines", "valid", now);
    oversized.body = "x".repeat(8193);
    let error = curator.apply(&oversized).await.expect_err("oversized");
    assert!(matches!(
        error,
        CuratorError::Validation(errors) if errors.contains(&KnowledgeError::BodyTooLong { max_bytes: 8192 })
    ));

    let mut too_many_citations = guideline_input(project, "project-guidelines", "valid", now);
    too_many_citations.citations = (0..17)
        .map(|_| KnowledgeCitation {
            kind: CitationKind::Project,
            reference: PROJECT_ID_FIXTURE.to_owned(),
            label: None,
        })
        .collect();
    let error = curator
        .apply(&too_many_citations)
        .await
        .expect_err("too many citations");
    assert!(matches!(
        error,
        CuratorError::Validation(errors) if errors.contains(&KnowledgeError::TooManyCitations { max: 16 })
    ));

    let mut bad_provenance = guideline_input(project, "project-guidelines", "valid", now);
    bad_provenance.actor = "Orchestrator Upper".to_owned();
    let error = curator
        .apply(&bad_provenance)
        .await
        .expect_err("bad provenance");
    assert!(matches!(
        error,
        CuratorError::Validation(errors) if errors.contains(&KnowledgeError::InvalidProvenance)
    ));

    let mut bad_idempotency = guideline_input(project, "project-guidelines", "valid", now);
    bad_idempotency.idempotency_key = Some("   ".to_owned());
    assert!(matches!(
        curator
            .apply(&bad_idempotency)
            .await
            .expect_err("idempotency"),
        CuratorError::InvalidIdempotencyKey
    ));

    let docs: i64 = sqlx::query_scalar("SELECT count(*) FROM knowledge_documents")
        .fetch_one(pool)
        .await
        .expect("docs");
    assert_eq!(docs, 0);
    assert_eq!(count_events(pool, project, "knowledge.curated").await, 0);
    let failure_count: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM audit_events \
         WHERE project_id = $1 AND action = 'knowledge.curated' AND outcome = 'failure'",
    )
    .bind(project)
    .fetch_one(pool)
    .await
    .expect("failure audit count");
    assert!(failure_count >= 6);
    let text = all_knowledge_text(pool).await;
    assert!(
        !text.contains(FAKE_SECRET),
        "secret leaked into DB/audit/events"
    );

    // Missing / archived projects fail cleanly with audit on archived.
    let missing = guideline_input(Uuid::now_v7(), "project-guidelines", "valid", now);
    assert!(matches!(
        curator.apply(&missing).await,
        Err(CuratorError::NotFound)
    ));
    sqlx::query("UPDATE projects SET status = 'archived', archived_at = now() WHERE id = $1")
        .bind(project)
        .execute(pool)
        .await
        .expect("archive");
    let archived = guideline_input(project, "project-guidelines", "valid", now);
    assert!(matches!(
        curator.apply(&archived).await,
        Err(CuratorError::Archived)
    ));
    let archived_audit: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM audit_events \
         WHERE project_id = $1 AND action = 'knowledge.curated' AND metadata->>'reason' = 'project_archived'",
    )
    .bind(project)
    .fetch_one(pool)
    .await
    .expect("archived audit");
    assert_eq!(archived_audit, 1);

    db.cleanup().await.expect("cleanup");
}

#[tokio::test]
async fn curator_idempotency_and_concurrent_writes_serialize_without_lost_history() {
    let Some(db) = migrated_test_db_or_skip(
        "curator_idempotency_and_concurrent_writes_serialize_without_lost_history",
    )
    .await
    else {
        return;
    };
    let pool = db.pool();
    let account = seed_account(pool, "curator-race@example.test", "member").await;
    let project = seed_project(pool, "knowledge-curator-race", account).await;
    let curator = CuratorService::new(pool.clone());
    let now = OffsetDateTime::from_unix_timestamp(1_800_000_000).expect("timestamp");

    let mut first = guideline_input(project, "project-guidelines", "First body", now);
    first.idempotency_key = Some("curator-idem-1".to_owned());
    let created = curator.apply(&first).await.expect("create");
    let doc_id = created.document().id;
    assert_eq!(created.document().version, 1);
    assert!(matches!(created, CuratorWriteOutcome::Created { .. }));

    let replay = curator
        .apply(&first)
        .await
        .expect("replay same key/content");
    assert!(matches!(replay, CuratorWriteOutcome::Unchanged { document } if document.id == doc_id));
    let docs: i64 = sqlx::query_scalar("SELECT count(*) FROM knowledge_documents")
        .fetch_one(pool)
        .await
        .expect("docs");
    assert_eq!(docs, 1);
    assert_eq!(count_events(pool, project, "knowledge.curated").await, 1);

    let mut conflicting = first.clone();
    conflicting.body = "Different body under same key".to_owned();
    let error = curator
        .apply(&conflicting)
        .await
        .expect_err("idempotency conflict");
    assert!(matches!(error, CuratorError::IdempotencyConflict));
    let docs: i64 = sqlx::query_scalar("SELECT count(*) FROM knowledge_documents")
        .fetch_one(pool)
        .await
        .expect("docs after conflict");
    assert_eq!(docs, 1);

    // Concurrent curator writes for the same guideline serialize on the project row lock.
    let curator_one = curator.clone();
    let curator_two = curator.clone();
    let mut one = guideline_input(
        project,
        "role-guidelines-programmer",
        "Concurrent A",
        now + Duration::seconds(1),
    );
    one.idempotency_key = Some("concurrent-a".to_owned());
    let mut two = guideline_input(
        project,
        "role-guidelines-programmer",
        "Concurrent B",
        now + Duration::seconds(2),
    );
    two.idempotency_key = Some("concurrent-b".to_owned());
    let (result_one, result_two) = tokio::join!(curator_one.apply(&one), curator_two.apply(&two));
    assert!(result_one.is_ok(), "first concurrent write failed");
    assert!(result_two.is_ok(), "second concurrent write failed");
    let active: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM knowledge_documents \
         WHERE project_id = $1 AND stable_key = 'role-guidelines-programmer' AND status = 'active'",
    )
    .bind(project)
    .fetch_one(pool)
    .await
    .expect("active count");
    assert_eq!(active, 1);
    let versions: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM knowledge_documents \
         WHERE project_id = $1 AND stable_key = 'role-guidelines-programmer'",
    )
    .bind(project)
    .fetch_one(pool)
    .await
    .expect("version count");
    assert_eq!(versions, 2);
    let active_row: (Uuid, i32, Option<Uuid>) = sqlx::query_as(
        "SELECT id, version, supersedes_id FROM knowledge_documents \
         WHERE project_id = $1 AND stable_key = 'role-guidelines-programmer' AND status = 'active'",
    )
    .bind(project)
    .fetch_one(pool)
    .await
    .expect("active row");
    assert_eq!(active_row.1, 2);
    let old_id = active_row.2.expect("supersedes pointer");
    let previous: (String, Option<Uuid>, i32) = sqlx::query_as(
        "SELECT status, superseded_by, version FROM knowledge_documents WHERE id = $1",
    )
    .bind(old_id)
    .fetch_one(pool)
    .await
    .expect("previous row");
    assert_eq!(previous.0, "superseded");
    assert_eq!(previous.1, Some(active_row.0));
    assert_eq!(previous.2, 1);
    let history_superseded: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM knowledge_document_history \
         WHERE project_id = $1 AND action = 'superseded' AND document_id = $2",
    )
    .bind(project)
    .bind(old_id)
    .fetch_one(pool)
    .await
    .expect("superseded history");
    assert_eq!(history_superseded, 1);
    let history_curated: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM knowledge_document_history \
         WHERE project_id = $1 AND action = 'curated' AND document_id IN \
           (SELECT id FROM knowledge_documents WHERE stable_key = 'role-guidelines-programmer')",
    )
    .bind(project)
    .fetch_one(pool)
    .await
    .expect("curated history");
    assert_eq!(history_curated, 2);
    assert_eq!(count_events(pool, project, "knowledge.curated").await, 3);
    assert_eq!(count_events(pool, project, "knowledge.superseded").await, 1);

    db.cleanup().await.expect("cleanup");
}

#[tokio::test]
async fn curated_rows_are_never_confirmed_by_general_service_and_provider_excludes_other_states() {
    let Some(db) = migrated_test_db_or_skip(
        "curated_rows_are_never_confirmed_by_general_service_and_provider_excludes_other_states",
    )
    .await
    else {
        return;
    };
    let pool = db.pool();
    let account = seed_account(pool, "curator-general@example.test", "member").await;
    let project = seed_project(pool, "knowledge-curator-general", account).await;
    let curator = CuratorService::new(pool.clone());
    let service = KnowledgeService::new(pool.clone());
    let provider = ActiveKnowledgeProvider::new(pool.clone());
    let now = OffsetDateTime::from_unix_timestamp(1_800_000_000).expect("timestamp");
    let insight = curator
        .apply(&guideline_input(
            project,
            "role-guidelines-reviewer",
            "Reviewer guidance",
            now,
        ))
        .await
        .expect("curator create");
    let curator_id = insight.document().id;

    // General service get/list/history work for reads, but general propose with reserved keys fails.
    let stored = service
        .get(project, curator_id, account, false)
        .await
        .expect("general read active curated doc");
    assert_eq!(stored.origin, "curator");
    let history = service
        .history(project, curator_id, account, false)
        .await
        .expect("curator history");
    assert_eq!(history.history.len(), 1);
    assert_eq!(history.history[0].action, "curated");

    // General proposal with reserved key is rejected and cannot activate/update curated docs.
    let reserved = service
        .propose(
            &atrium_server::knowledge::ProposalContext {
                project_id: project,
                account_id: account,
                token_id: None,
                now,
                idempotency: None,
                request_meta: KnowledgeRequestMeta::default(),
            },
            &atrium_core::knowledge::KnowledgeDocumentDraft {
                stable_key: Some("role-guidelines-reviewer".to_owned()),
                scope: CoreScope::Role,
                role_key: Some("reviewer".to_owned()),
                title: "Attempted overwrite".to_owned(),
                summary: None,
                body: "Attempt to hijack curated guideline".to_owned(),
                citations: Vec::new(),
            },
        )
        .await;
    assert!(matches!(
        reserved,
        Err(atrium_server::knowledge::KnowledgeServiceError::Validation(errors))
            if errors.contains(&KnowledgeError::ReservedCuratorKey)
    ));

    // Provider returns only Active curated doc; after supersede only the new version remains.
    let slice = provider
        .load_slice(project, Some("reviewer"))
        .await
        .expect("slice");
    assert_eq!(slice.documents.len(), 1);
    assert_eq!(slice.documents[0].document_id, curator_id.to_string());
    let superseded = curator
        .apply(&guideline_input(
            project,
            "role-guidelines-reviewer",
            "Reviewer guidance v2",
            now + Duration::seconds(1),
        ))
        .await
        .expect("supersede");
    let CuratorWriteOutcome::Superseded { document, .. } = superseded else {
        panic!("expected superseded");
    };
    let slice = provider
        .load_slice(project, Some("reviewer"))
        .await
        .expect("slice v2");
    assert_eq!(slice.documents.len(), 1);
    assert_eq!(slice.documents[0].document_id, document.id.to_string());
    assert_eq!(slice.documents[0].body, "Reviewer guidance v2");
    assert!(
        !slice
            .documents
            .iter()
            .any(|doc| doc.document_id == curator_id.to_string())
    );

    db.cleanup().await.expect("cleanup");
}
