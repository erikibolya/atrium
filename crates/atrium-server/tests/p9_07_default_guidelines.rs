//! Default Active project/role knowledge guidelines bootstrap, empty-project backfill and
//! trusted curator integration tests against real PostgreSQL.

#![allow(clippy::too_many_lines)]

#[path = "p7_03_support/mod.rs"]
mod p7_03_support;
#[path = "support/mod.rs"]
mod support;

use std::collections::{BTreeMap, BTreeSet};

use atrium_core::knowledge::{
    CURATOR_GUIDELINES, CURATOR_STABLE_KEYS, CitationKind, DocumentStatus, KnowledgeCitation,
    KnowledgeDocumentDraft, KnowledgeError, KnowledgeScope as CoreScope, is_canonical_uuid_v7,
};
use atrium_server::knowledge::{
    ActiveKnowledgeProvider, CuratorError, CuratorService, CuratorWriteInput, CuratorWriteOutcome,
    GuidelinesSeedOutcome, KnowledgeRequestMeta, KnowledgeService, ListKnowledgeFilter,
    ProposalContext,
};
use axum::http::{Method, StatusCode};
use p7_03_support::{TestApp, login, seed_account, send, send_json};
use serde_json::json;
use sqlx::PgPool;
use time::OffsetDateTime;
use uuid::Uuid;

use support::db::{empty_test_db_or_skip, migrated_test_db_or_skip};

fn dt(value: &str) -> OffsetDateTime {
    let ts = atrium_contracts::time::Timestamp::parse(value).expect("parse timestamp");
    OffsetDateTime::from_unix_timestamp_nanos(i128::from(ts.unix_millis()) * 1_000_000)
        .expect("convert timestamp")
}

async fn apply_migrations_through_0024(pool: &PgPool) {
    for sql in [
        include_str!("../migrations/0001_baseline.sql"),
        include_str!("../migrations/0002_runtime.sql"),
        include_str!("../migrations/0003_artifacts.sql"),
        include_str!("../migrations/0004_worker_protocol.sql"),
        include_str!("../migrations/0005_budgets.sql"),
        include_str!("../migrations/0006_knowledge.sql"),
        include_str!("../migrations/0007_audit_tasks.sql"),
        include_str!("../migrations/0008_mcp.sql"),
        include_str!("../migrations/0009_supervisor.sql"),
        include_str!("../migrations/0010_updates.sql"),
        include_str!("../migrations/0011_artifacts_blob.sql"),
        include_str!("../migrations/0012_design.sql"),
        include_str!("../migrations/0013_visual.sql"),
        include_str!("../migrations/0014_preferences.sql"),
        include_str!("../migrations/0015_preview.sql"),
        include_str!("../migrations/0016_proof.sql"),
        include_str!("../migrations/0018_brief.sql"),
        include_str!("../migrations/0019_lifecycle.sql"),
        include_str!("../migrations/0020_teams.sql"),
        include_str!("../migrations/0021_project_schedule.sql"),
        include_str!("../migrations/0022_autonomy.sql"),
        include_str!("../migrations/0023_knowledge_curation.sql"),
        include_str!("../migrations/0024_default_project_roster.sql"),
    ] {
        sqlx::raw_sql(sql)
            .execute(pool)
            .await
            .expect("apply pre-guideline migration");
    }
}

async fn guideline_rows(
    pool: &PgPool,
    project_id: Uuid,
) -> Vec<(
    String,
    String,
    String,
    String,
    Option<String>,
    String,
    String,
)> {
    sqlx::query_as(
        "SELECT stable_key, status, origin, scope, role_key, title, body \
         FROM knowledge_documents WHERE project_id = $1 ORDER BY stable_key",
    )
    .bind(project_id)
    .fetch_all(pool)
    .await
    .expect("guideline rows")
}

#[tokio::test]
async fn new_project_seeds_active_guidelines_and_curator_updates_preserve_trust() {
    let Some(db) = migrated_test_db_or_skip("p907_new_project_guidelines").await else {
        return;
    };
    let app = TestApp::new(&db, dt("2026-08-01T10:00:00.000Z"));
    let owner = seed_account(&app.pool, "p907-owner@example.test", "owner").await;
    let session = login(&app, "p907-owner@example.test").await;
    let created = send_json(
        &app,
        Method::POST,
        "/api/v1/projects",
        session.mutation_headers(),
        Some(&json!({"name": "Guidelines Project", "slug": "guidelines-project"})),
    )
    .await;
    assert_eq!(created.status, StatusCode::OK, "{}", created.text);
    let project_id = Uuid::parse_str(created.body["id"].as_str().unwrap()).unwrap();

    let rows = guideline_rows(&app.pool, project_id).await;
    assert_eq!(rows.len(), CURATOR_GUIDELINES.len());
    let by_key: BTreeMap<_, _> = rows.iter().map(|row| (row.0.as_str(), row)).collect();
    let expected_keys: BTreeSet<&str> = CURATOR_STABLE_KEYS.into_iter().collect();
    assert_eq!(
        by_key.keys().copied().collect::<BTreeSet<_>>(),
        expected_keys
    );
    for guideline in CURATOR_GUIDELINES {
        let row = by_key.get(guideline.stable_key).expect("seeded key");
        assert_eq!(row.1, "active");
        assert_eq!(row.2, "curator");
        assert_eq!(row.3, guideline.scope.as_str());
        assert_eq!(row.4.as_deref(), guideline.role_key);
        assert_eq!(row.5, guideline.title);
        assert_eq!(row.6, guideline.body);
        assert!(
            row.6.len() > 500,
            "{} guideline must be substantive",
            guideline.stable_key
        );
    }
    let project_body = &by_key["project-guidelines"].6;
    for needle in ["AGENTS.md", "PostgreSQL", "worktree", "secrets", "tests"] {
        assert!(
            project_body.contains(needle),
            "project guidelines missing {needle}"
        );
    }
    assert!(
        by_key["role-guidelines-programmer"]
            .6
            .contains("regression test")
    );
    assert!(by_key["role-guidelines-reviewer"].6.contains("read-only"));
    assert!(
        by_key["role-guidelines-orchestrator"]
            .6
            .contains("supervisor")
    );
    assert!(
        by_key["role-guidelines-qa"]
            .6
            .contains("acceptance criteria")
    );
    assert!(
        by_key["role-guidelines-designer"]
            .6
            .contains("Design Studio")
    );

    // HTTP list/active reads expose all five Active defaults; each role slice sees project + role.
    let listed = send(
        &app,
        Method::GET,
        &format!("/api/v1/projects/{project_id}/knowledge"),
        session.read_headers(),
        None,
    )
    .await;
    assert_eq!(listed.status, StatusCode::OK, "{}", listed.text);
    assert_eq!(
        listed.body["items"].as_array().unwrap().len(),
        CURATOR_GUIDELINES.len()
    );
    let provider = ActiveKnowledgeProvider::new(app.pool.clone());
    for role in ["orchestrator", "designer", "programmer", "reviewer", "qa"] {
        let slice = provider
            .load_slice(project_id, Some(role))
            .await
            .expect("slice");
        assert_eq!(slice.documents.len(), 2, "role {role} slice");
        let keys: BTreeSet<_> = slice
            .documents
            .iter()
            .filter_map(|doc| doc.stable_key.clone())
            .collect();
        assert_eq!(
            keys,
            BTreeSet::from([
                "project-guidelines".to_owned(),
                format!("role-guidelines-{role}")
            ])
        );
    }

    // Re-running the bootstrap/curator seed is idempotent and never duplicates docs.
    let curator = CuratorService::new(app.pool.clone());
    let now = dt("2026-08-01T10:05:00.000Z");
    let replay = curator
        .ensure_default_guidelines(project_id, now)
        .await
        .expect("replay seed");
    assert_eq!(replay.action(), "skipped_existing");
    assert!(replay.documents().is_empty());
    assert_eq!(
        guideline_rows(&app.pool, project_id).await.len(),
        CURATOR_GUIDELINES.len()
    );

    // The trusted curator can update an allowlisted guideline (including qa) with supersede history.
    let guideline = CURATOR_GUIDELINES
        .iter()
        .find(|guideline| guideline.stable_key == "role-guidelines-qa")
        .expect("qa guideline");
    let updated_body =
        "Updated QA guideline: verify acceptance criteria, regressions and security evidence.";
    let outcome = curator
        .apply(&CuratorWriteInput {
            project_id,
            stable_key: guideline.stable_key.to_owned(),
            title: guideline.title.to_owned(),
            summary: Some(guideline.summary.to_owned()),
            body: updated_body.to_owned(),
            citations: vec![KnowledgeCitation {
                kind: CitationKind::Project,
                reference: project_id.to_string(),
                label: Some("Project".to_owned()),
            }],
            actor: "orchestrator".to_owned(),
            source: "auto_curator".to_owned(),
            idempotency_key: Some("p907-qa-update".to_owned()),
            now,
        })
        .await
        .expect("curator update");
    let CuratorWriteOutcome::Superseded { document, .. } = outcome else {
        panic!("expected superseded outcome");
    };
    assert_eq!(document.version, 2);
    assert_eq!(document.status, DocumentStatus::Active);
    let active_qa: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM knowledge_documents \
         WHERE project_id = $1 AND stable_key = 'role-guidelines-qa' AND status = 'active'",
    )
    .bind(project_id)
    .fetch_one(&app.pool)
    .await
    .expect("active qa");
    assert_eq!(active_qa, 1);
    let qa_slice = provider
        .load_slice(project_id, Some("qa"))
        .await
        .expect("qa slice");
    assert!(
        qa_slice
            .documents
            .iter()
            .any(|doc| doc.body == updated_body)
    );

    // General proposals cannot claim reserved guideline keys; ordinary proposals stay Proposed
    // and never become Active implicitly through bootstrap/maintenance or active reads.
    let service = KnowledgeService::new(app.pool.clone());
    let reserved = service
        .propose(
            &ProposalContext {
                project_id,
                account_id: owner,
                token_id: None,
                now,
                idempotency: None,
                request_meta: KnowledgeRequestMeta::default(),
            },
            &KnowledgeDocumentDraft {
                stable_key: Some("role-guidelines-qa".to_owned()),
                scope: CoreScope::Role,
                role_key: Some("qa".to_owned()),
                title: "Reserved overwrite".to_owned(),
                summary: None,
                body: "Attempt to hijack a curated guideline.".to_owned(),
                citations: Vec::new(),
            },
        )
        .await;
    assert!(matches!(
        reserved,
        Err(atrium_server::knowledge::KnowledgeServiceError::Validation(errors))
            if errors.contains(&KnowledgeError::ReservedCuratorKey)
    ));
    let proposed = service
        .propose(
            &ProposalContext {
                project_id,
                account_id: owner,
                token_id: None,
                now,
                idempotency: None,
                request_meta: KnowledgeRequestMeta::default(),
            },
            &KnowledgeDocumentDraft {
                stable_key: Some("team-notes".to_owned()),
                scope: CoreScope::Project,
                role_key: None,
                title: "Team notes".to_owned(),
                summary: None,
                body: "Proposed note that must wait for human approval.".to_owned(),
                citations: Vec::new(),
            },
        )
        .await
        .expect("ordinary proposal");
    let atrium_server::knowledge::WriteOutcome::Applied(proposed_view) = proposed else {
        panic!("expected applied proposal");
    };
    assert_eq!(proposed_view.status.as_str(), "proposed");
    let skipped = curator
        .ensure_default_guidelines(project_id, now)
        .await
        .expect("seed skips existing docs");
    assert!(matches!(
        skipped,
        GuidelinesSeedOutcome::SkippedExisting { .. }
    ));
    let still_proposed: String =
        sqlx::query_scalar("SELECT status FROM knowledge_documents WHERE id = $1")
            .bind(proposed_view.id.as_uuid())
            .fetch_one(&app.pool)
            .await
            .expect("status");
    assert_eq!(still_proposed, "proposed");
    let slice = provider
        .load_slice(project_id, Some("qa"))
        .await
        .expect("slice");
    assert!(
        slice
            .documents
            .iter()
            .all(|doc| doc.document_id != proposed_view.id.as_uuid().to_string())
    );
    assert!(matches!(
        curator
            .apply(&CuratorWriteInput {
                project_id,
                stable_key: "not-allowlisted".to_owned(),
                title: "Bad".to_owned(),
                summary: None,
                body: "Not allowlisted".to_owned(),
                citations: Vec::new(),
                actor: "orchestrator".to_owned(),
                source: "auto_curator".to_owned(),
                idempotency_key: None,
                now,
            })
            .await,
        Err(CuratorError::Validation(errors))
            if errors.contains(&KnowledgeError::CuratorKeyNotAllowed)
    ));
}

#[tokio::test]
async fn backfill_migration_seeds_only_empty_projects_idempotently_without_overwrite() {
    let Some(db) = empty_test_db_or_skip("p907_guidelines_backfill").await else {
        return;
    };
    let pool = db.pool();
    apply_migrations_through_0024(pool).await;
    let account = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO accounts (id, email, display_name) \
         VALUES ($1, 'legacy-guidelines@example.test', 'Legacy')",
    )
    .bind(account)
    .execute(pool)
    .await
    .expect("insert account");
    let empty_project = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO projects (id, name, slug, default_branch, created_by) \
         VALUES ($1, 'Empty Legacy', 'empty-legacy', 'dev', $2)",
    )
    .bind(empty_project)
    .bind(account)
    .execute(pool)
    .await
    .expect("insert empty project");
    let existing_project = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO projects (id, name, slug, default_branch, created_by) \
         VALUES ($1, 'Existing Legacy', 'existing-legacy', 'dev', $2)",
    )
    .bind(existing_project)
    .bind(account)
    .execute(pool)
    .await
    .expect("insert existing project");
    let existing_doc = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO knowledge_documents ( \
            id, project_id, stable_key, scope, status, origin, title, body, content_bytes, \
            content_hash, created_by \
         ) VALUES ($1, $2, 'project-guidelines', 'project', 'proposed', 'proposal', \
                   'Legacy Proposed Guidelines', 'User authored proposal must remain Proposed.', \
                   47, $3, $4)",
    )
    .bind(existing_doc)
    .bind(existing_project)
    .bind(format!("sha256:{}", "a".repeat(64)))
    .bind(account)
    .execute(pool)
    .await
    .expect("insert existing proposed doc");

    let backfill = include_str!("../migrations/0025_default_project_guidelines.sql");
    sqlx::raw_sql(backfill)
        .execute(pool)
        .await
        .expect("apply guideline backfill");
    // The current service reads/writes the additive team scope added by 0033 and the run/design
    // provenance columns added by 0034.
    sqlx::raw_sql(include_str!(
        "../migrations/0033_team_runtime_capabilities.sql"
    ))
    .execute(pool)
    .await
    .expect("apply current team scope migration");
    sqlx::raw_sql(include_str!(
        "../migrations/0034_run_evidence_knowledge.sql"
    ))
    .execute(pool)
    .await
    .expect("apply current knowledge provenance migration");
    let designer_backfill = include_str!("../migrations/0049_designer_orchestrator_singleton.sql");
    sqlx::raw_sql(designer_backfill)
        .execute(pool)
        .await
        .expect("apply designer guideline backfill");

    let empty_rows = guideline_rows(pool, empty_project).await;
    assert_eq!(empty_rows.len(), 6);
    let keys: BTreeSet<&str> = empty_rows.iter().map(|row| row.0.as_str()).collect();
    assert_eq!(
        keys,
        CURATOR_STABLE_KEYS.into_iter().collect::<BTreeSet<_>>()
    );
    for row in &empty_rows {
        assert_eq!(row.1, "active");
        assert_eq!(row.2, "curator");
        assert!(row.6.len() > 500);
    }
    let existing_rows = guideline_rows(pool, existing_project).await;
    assert_eq!(existing_rows.len(), 1);
    assert_eq!(existing_rows[0].0, "project-guidelines");
    assert_eq!(existing_rows[0].1, "proposed");
    assert_eq!(existing_rows[0].2, "proposal");
    assert_eq!(existing_rows[0].5, "Legacy Proposed Guidelines");
    assert_eq!(
        existing_rows[0].6,
        "User authored proposal must remain Proposed."
    );

    // Fetch the backfilled project's knowledge list/detail/history through the server service and
    // verify every seeded document, history, event and audit id is a canonical UUIDv7.
    let service = KnowledgeService::new(pool.clone());
    let list_filter = ListKnowledgeFilter {
        team_id: None,
        project_id: empty_project,
        account_id: account,
        manager_view: true,
        statuses: Vec::new(),
        scope: None,
        role_key: None,
        stable_key: None,
        limit: 50,
        cursor: None,
    };
    let listed = service
        .list(&list_filter)
        .await
        .expect("backfilled knowledge list");
    assert_eq!(listed.items.len(), 6);
    assert!(listed.next_cursor.is_none());
    let mut seeded_doc_ids = BTreeSet::new();
    let mut seeded_history_ids = BTreeSet::new();
    for item in &listed.items {
        assert!(
            is_canonical_uuid_v7(&item.id.to_string()),
            "seeded document id is not UUIDv7: {}",
            item.id
        );
        assert!(seeded_doc_ids.insert(item.id));
        let detail = service
            .get(empty_project, item.id, account, true)
            .await
            .expect("backfilled knowledge detail");
        assert_eq!(detail.id, item.id);
        assert_eq!(detail.status, DocumentStatus::Active);
        assert!(is_canonical_uuid_v7(&detail.id.to_string()));
        let history = service
            .history(empty_project, item.id, account, true)
            .await
            .expect("backfilled knowledge history");
        assert_eq!(history.document.id, item.id);
        assert_eq!(history.versions.len(), 1);
        assert_eq!(history.history.len(), 1);
        for entry in &history.history {
            assert!(
                is_canonical_uuid_v7(&entry.id.to_string()),
                "seeded history id is not UUIDv7: {}",
                entry.id
            );
            assert_eq!(entry.document_id, item.id);
            assert!(seeded_history_ids.insert(entry.id));
        }
    }
    assert_eq!(seeded_doc_ids.len(), 6);
    assert_eq!(seeded_history_ids.len(), 6);

    let event_rows: Vec<(Uuid, String)> = sqlx::query_as(
        "SELECT event_id, resource_id FROM events \
         WHERE project_id = $1 AND type = 'knowledge.curated'",
    )
    .bind(empty_project)
    .fetch_all(pool)
    .await
    .expect("seeded events");
    assert_eq!(event_rows.len(), 6);
    let mut seeded_event_ids = BTreeSet::new();
    for (event_id, resource_id) in &event_rows {
        assert!(
            is_canonical_uuid_v7(&event_id.to_string()),
            "event id is not UUIDv7: {event_id}"
        );
        assert!(seeded_event_ids.insert(*event_id));
        let resource_id = Uuid::parse_str(resource_id).expect("event resource id");
        assert!(is_canonical_uuid_v7(&resource_id.to_string()));
        assert!(seeded_doc_ids.contains(&resource_id));
    }
    assert_eq!(seeded_event_ids.len(), 6);

    let audit_rows: Vec<(Uuid, Option<Uuid>)> = sqlx::query_as(
        "SELECT id, target_id FROM audit_events \
         WHERE project_id = $1 AND action = 'knowledge.curated'",
    )
    .bind(empty_project)
    .fetch_all(pool)
    .await
    .expect("seeded audit rows");
    assert_eq!(audit_rows.len(), 6);
    let mut seeded_audit_ids = BTreeSet::new();
    for (audit_id, target_id) in &audit_rows {
        assert!(
            is_canonical_uuid_v7(&audit_id.to_string()),
            "audit id is not UUIDv7: {audit_id}"
        );
        assert!(seeded_audit_ids.insert(*audit_id));
        let target_id = target_id.expect("audit target id");
        assert!(is_canonical_uuid_v7(&target_id.to_string()));
        assert!(seeded_doc_ids.contains(&target_id));
    }
    assert_eq!(seeded_audit_ids.len(), 6);

    // Audit/history/events exist once per seeded document and the proposed row stayed Proposed.
    let history_count: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM knowledge_document_history \
         WHERE project_id = $1 AND action = 'curated'",
    )
    .bind(empty_project)
    .fetch_one(pool)
    .await
    .expect("history count");
    assert_eq!(history_count, 6);
    let existing_history: i64 =
        sqlx::query_scalar("SELECT count(*) FROM knowledge_document_history WHERE project_id = $1")
            .bind(existing_project)
            .fetch_one(pool)
            .await
            .expect("existing history");
    assert_eq!(existing_history, 0);

    // Re-applying the backfill is idempotent: no duplicates, no history rewrites, no overwrites.
    sqlx::raw_sql(backfill)
        .execute(pool)
        .await
        .expect("rerun guideline backfill");
    sqlx::raw_sql(designer_backfill)
        .execute(pool)
        .await
        .expect("rerun designer guideline backfill");
    assert_eq!(guideline_rows(pool, empty_project).await.len(), 6);
    assert_eq!(guideline_rows(pool, existing_project).await.len(), 1);
    let history_after: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM knowledge_document_history \
         WHERE project_id = $1 AND action = 'curated'",
    )
    .bind(empty_project)
    .fetch_one(pool)
    .await
    .expect("history after");
    assert_eq!(history_after, 6);
    let listed_after = service
        .list(&list_filter)
        .await
        .expect("backfilled knowledge list after rerun");
    let ids_after: BTreeSet<Uuid> = listed_after.items.iter().map(|item| item.id).collect();
    assert_eq!(ids_after, seeded_doc_ids);
    let existing_status: String =
        sqlx::query_scalar("SELECT status FROM knowledge_documents WHERE id = $1")
            .bind(existing_doc)
            .fetch_one(pool)
            .await
            .expect("existing status");
    assert_eq!(existing_status, "proposed");

    db.cleanup().await.expect("cleanup");
}
