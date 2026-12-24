//! P3-05 prompt integration tests with the P2-05 deterministic renderer: Active-only same-project
//! knowledge with citations and caps, Proposed/rejected/superseded/other-project absence,
//! supersede replacement and redaction defense in depth.

#![allow(clippy::too_many_lines)]

mod support;

use atrium_contracts::knowledge::KnowledgeDocumentStatus;
use atrium_core::TaskKind;
use atrium_core::knowledge::{
    CitationKind, KnowledgeCitation, KnowledgeDocumentDraft, KnowledgeScope as CoreScope,
};
use atrium_core::prompt::{
    AgentPromptInput, PromptCaps, SECTION_KNOWLEDGE, render_agent_prompt_with_redaction,
};
use atrium_core::redaction::{REDACTED, RedactionConfig};
use atrium_server::knowledge::{
    ActiveKnowledgeProvider, DecisionContext, KnowledgeRequestMeta, KnowledgeService,
    ProposalContext, WriteOutcome,
};
use atrium_server::tokens::hash_token;
use sqlx::PgPool;
use time::{Duration, OffsetDateTime};
use uuid::Uuid;

use support::db::migrated_test_db_or_skip;

const FAKE_SECRET: &str = "atr_pat_TEST_0123456789abcdefghijklmnopqrstuvwxyz";

async fn seed_account(pool: &PgPool, email: &str) -> Uuid {
    let id = Uuid::now_v7();
    let hash = hash_token("TEST_P305_Password!Value");
    sqlx::query(
        "INSERT INTO accounts (id, email, display_name, password_hash, global_role, status) \
         VALUES ($1, $2, 'Prompt User', $3, 'member', 'active')",
    )
    .bind(id)
    .bind(email)
    .bind(hash)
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
    role_key: Option<&str>,
    stable_key: Option<&str>,
    title: &str,
    body: &str,
) -> KnowledgeDocumentDraft {
    KnowledgeDocumentDraft {
        stable_key: stable_key.map(str::to_owned),
        scope,
        role_key: role_key.map(str::to_owned),
        title: title.to_owned(),
        summary: None,
        body: body.to_owned(),
        citations: vec![KnowledgeCitation {
            kind: CitationKind::Task,
            reference: "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e03".to_owned(),
            label: Some("Task evidence".to_owned()),
        }],
    }
}

async fn create_active(
    service: &KnowledgeService,
    project: Uuid,
    account: Uuid,
    now: OffsetDateTime,
    draft: &KnowledgeDocumentDraft,
) -> Uuid {
    let proposed = service
        .propose(
            &ProposalContext {
                project_id: project,
                account_id: account,
                token_id: None,
                now,
                idempotency: None,
                request_meta: KnowledgeRequestMeta::default(),
            },
            draft,
        )
        .await
        .expect("propose");
    let WriteOutcome::Applied(view) = proposed else {
        panic!("expected applied proposal");
    };
    let id = view.id.as_uuid();
    let approved = service
        .approve(&DecisionContext {
            project_id: project,
            document_id: id,
            account_id: account,
            now: now + Duration::seconds(1),
            expected_revision: None,
            if_match: None,
            note: None,
            idempotency: None,
            request_meta: KnowledgeRequestMeta::default(),
        })
        .await
        .expect("approve");
    let WriteOutcome::Applied(view) = approved else {
        panic!("expected applied approval");
    };
    assert_eq!(view.status, KnowledgeDocumentStatus::Active);
    id
}

async fn insert_legacy_secret_active_row(
    pool: &PgPool,
    project: Uuid,
    account: Uuid,
    body: &str,
) -> Uuid {
    let id = Uuid::now_v7();
    let hash = format!("sha256:{}", "b".repeat(64));
    let bytes = i32::try_from(body.len()).expect("bytes");
    sqlx::query(
        "INSERT INTO knowledge_documents ( \
            id, project_id, stable_key, scope, role_key, status, origin, title, body, citations, \
            content_bytes, content_hash, caps, version, created_by, approved_by, approved_at, \
            revision, created_at, updated_at \
         ) VALUES ( \
            $1, $2, NULL, 'project', NULL, 'active', 'proposal', 'Legacy secret row', $3, \
            '[]'::jsonb, $4, $5, '{}'::jsonb, 1, $6, $6, now(), 1, now(), now() \
         )",
    )
    .bind(id)
    .bind(project)
    .bind(body)
    .bind(bytes)
    .bind(hash)
    .bind(account)
    .execute(pool)
    .await
    .expect("insert legacy active row");
    id
}

fn prompt_input(
    role_key: &str,
    knowledge: Vec<atrium_core::prompt::KnowledgeEntry>,
) -> AgentPromptInput {
    AgentPromptInput {
        project_name: "Atrium".to_owned(),
        role_key: Some(role_key.to_owned()),
        role_instructions: None,
        agent_instructions: None,
        default_branch: "dev".to_owned(),
        verify_command: Some("cargo test".to_owned()),
        task_title: "Knowledge prompt integration".to_owned(),
        task_description: "Implement the requested change using active project knowledge."
            .to_owned(),
        acceptance_criteria: "Tests pass and only active knowledge is referenced.".to_owned(),
        task_kind: TaskKind::Implementation,
        priority: Some(1),
        attempt: 1,
        retry_guidance: None,
        previous_feedback: None,
        failure_reason: None,
        knowledge,
        evidence: Vec::new(),
        visual_context: Vec::new(),
        output_language: None,
    }
}

#[tokio::test]
async fn rendered_prompt_contains_only_active_same_project_role_knowledge_with_citations() {
    let Some(db) = migrated_test_db_or_skip(
        "rendered_prompt_contains_only_active_same_project_role_knowledge_with_citations",
    )
    .await
    else {
        return;
    };
    let pool = db.pool();
    let account = seed_account(pool, "prompt@example.test").await;
    let project = seed_project(pool, "knowledge-prompt", account).await;
    let other_project = seed_project(pool, "knowledge-prompt-other", account).await;
    let service = KnowledgeService::new(pool.clone());
    let provider = ActiveKnowledgeProvider::new(pool.clone());
    let now = OffsetDateTime::from_unix_timestamp(1_800_000_000).expect("timestamp");

    // Active project + role guidance.
    let project_doc = create_active(
        &service,
        project,
        account,
        now,
        &draft(
            CoreScope::Project,
            None,
            None,
            "Active project guidelines",
            "PROJECT_ACTIVE_MARKER: always run the full test suite.",
        ),
    )
    .await;
    let programmer_doc = create_active(
        &service,
        project,
        account,
        now + Duration::seconds(2),
        &draft(
            CoreScope::Role,
            Some("programmer"),
            None,
            "Active programmer guidelines",
            "PROGRAMMER_ACTIVE_MARKER: keep diffs focused.",
        ),
    )
    .await;
    let _reviewer_doc = create_active(
        &service,
        project,
        account,
        now + Duration::seconds(4),
        &draft(
            CoreScope::Role,
            Some("reviewer"),
            None,
            "Reviewer-only guidance",
            "REVIEWER_ONLY_MARKER: never shown to programmer prompts.",
        ),
    )
    .await;

    // Proposed and rejected knowledge never reaches prompts.
    let proposed = service
        .propose(
            &ProposalContext {
                project_id: project,
                account_id: account,
                token_id: None,
                now: now + Duration::seconds(6),
                idempotency: None,
                request_meta: KnowledgeRequestMeta::default(),
            },
            &draft(
                CoreScope::Project,
                None,
                None,
                "Proposed draft",
                "PROPOSED_MARKER: must never reach any prompt.",
            ),
        )
        .await
        .expect("propose");
    let WriteOutcome::Applied(proposed_view) = proposed else {
        panic!("expected applied");
    };
    assert_eq!(proposed_view.status, KnowledgeDocumentStatus::Proposed);
    let rejected_candidate = service
        .propose(
            &ProposalContext {
                project_id: project,
                account_id: account,
                token_id: None,
                now: now + Duration::seconds(7),
                idempotency: None,
                request_meta: KnowledgeRequestMeta::default(),
            },
            &draft(
                CoreScope::Project,
                None,
                None,
                "Rejected draft",
                "REJECTED_MARKER: must never reach any prompt.",
            ),
        )
        .await
        .expect("propose rejected candidate");
    let WriteOutcome::Applied(rejected_view) = rejected_candidate else {
        panic!("expected applied");
    };
    service
        .reject(&DecisionContext {
            project_id: project,
            document_id: rejected_view.id.as_uuid(),
            account_id: account,
            now: now + Duration::seconds(8),
            expected_revision: None,
            if_match: None,
            note: Some("No".to_owned()),
            idempotency: None,
            request_meta: KnowledgeRequestMeta::default(),
        })
        .await
        .expect("reject");
    let _ = proposed_view;

    // Other project active knowledge never crosses project scopes.
    let _other_doc = create_active(
        &service,
        other_project,
        account,
        now + Duration::seconds(9),
        &draft(
            CoreScope::Project,
            None,
            None,
            "Other project guidelines",
            "OTHER_PROJECT_MARKER: must not leak to project prompts.",
        ),
    )
    .await;

    // A legacy/directly-inserted row containing a secret is redacted by the provider/renderer.
    let legacy_secret = insert_legacy_secret_active_row(
        pool,
        project,
        account,
        &format!("LEGACY_SECRET_MARKER: legacy token {FAKE_SECRET} must be redacted."),
    )
    .await;

    // Superseded version is replaced after approval of the next stable-key version.
    let old_version = create_active(
        &service,
        project,
        account,
        now + Duration::seconds(10),
        &draft(
            CoreScope::Project,
            None,
            Some("style-guide"),
            "Style guide v1",
            "SUPERSEDED_MARKER: old guidance should be gone.",
        ),
    )
    .await;
    let new_version = create_active(
        &service,
        project,
        account,
        now + Duration::seconds(12),
        &draft(
            CoreScope::Project,
            None,
            Some("style-guide"),
            "Style guide v2",
            "SUPERSEDED_REPLACEMENT_MARKER: current guidance.",
        ),
    )
    .await;
    assert_ne!(old_version, new_version);

    let entries = provider
        .load_prompt_entries(project, Some("programmer"))
        .await
        .expect("prompt entries");
    let slice = provider
        .load_slice(project, Some("programmer"))
        .await
        .expect("slice");
    assert!(
        slice
            .documents
            .iter()
            .any(|doc| doc.document_id == project_doc.to_string())
    );
    assert!(
        slice
            .documents
            .iter()
            .any(|doc| doc.document_id == programmer_doc.to_string())
    );
    assert!(
        slice
            .documents
            .iter()
            .any(|doc| doc.document_id == new_version.to_string())
    );
    assert!(
        slice
            .documents
            .iter()
            .all(|doc| doc.document_id != old_version.to_string())
    );
    assert!(
        slice
            .documents
            .iter()
            .all(|doc| doc.document_id != proposed_view.id.to_string())
    );
    assert!(
        slice
            .documents
            .iter()
            .all(|doc| doc.citations.len() == 1 || doc.document_id == legacy_secret.to_string())
    );

    let caps = PromptCaps::default();
    let redaction = RedactionConfig::default();
    let rendered = render_agent_prompt_with_redaction(
        &prompt_input("programmer", entries.clone()),
        &caps,
        &redaction,
    );
    assert_eq!(rendered.bytes, rendered.text.len());
    assert!(rendered.bytes <= caps.total_bytes);
    assert!(rendered.text.contains(SECTION_KNOWLEDGE));
    for expected in [
        "PROJECT_ACTIVE_MARKER",
        "PROGRAMMER_ACTIVE_MARKER",
        "SUPERSEDED_REPLACEMENT_MARKER",
        "LEGACY_SECRET_MARKER",
    ] {
        assert!(rendered.text.contains(expected), "missing {expected}");
    }
    for absent in [
        "PROPOSED_MARKER",
        "REJECTED_MARKER",
        "REVIEWER_ONLY_MARKER",
        "OTHER_PROJECT_MARKER",
        "SUPERSEDED_MARKER",
        FAKE_SECRET,
    ] {
        assert!(
            !rendered.text.contains(absent),
            "leaked {absent} into prompt"
        );
    }
    assert!(rendered.text.contains(REDACTED));
    assert!(rendered.citations.len() >= 3);
    let cited_ids: Vec<&str> = rendered
        .citations
        .iter()
        .map(|citation| citation.document_id.as_str())
        .collect();
    assert!(cited_ids.contains(&project_doc.to_string().as_str()));
    assert!(cited_ids.contains(&programmer_doc.to_string().as_str()));
    assert!(cited_ids.contains(&new_version.to_string().as_str()));
    assert!(!cited_ids.contains(&old_version.to_string().as_str()));
    assert!(!cited_ids.contains(&proposed_view.id.to_string().as_str()));
    assert_eq!(rendered.citations[0].marker, "[K1]");

    // Deterministic rendering.
    let rendered_again =
        render_agent_prompt_with_redaction(&prompt_input("programmer", entries), &caps, &redaction);
    assert_eq!(rendered, rendered_again);

    // Prompt renderer's own knowledge byte cap still applies on top of provider caps.
    let tight_caps = PromptCaps::new()
        .with_total_bytes(1600)
        .with_knowledge_total_bytes(350);
    let entries_tight = provider
        .load_prompt_entries(project, Some("programmer"))
        .await
        .expect("entries tight");
    let tight = render_agent_prompt_with_redaction(
        &prompt_input("programmer", entries_tight),
        &tight_caps,
        &redaction,
    );
    assert!(tight.bytes <= 1600);
    assert!(tight.truncated);
    assert!(!tight.text.contains(FAKE_SECRET));

    // Role-filtered project-only provider (None) contains project entries and no role entries.
    let project_only = provider
        .load_prompt_entries(project, None)
        .await
        .expect("project-only entries");
    let project_only_rendered = render_agent_prompt_with_redaction(
        &prompt_input("programmer", project_only),
        &caps,
        &redaction,
    );
    assert!(project_only_rendered.text.contains("PROJECT_ACTIVE_MARKER"));
    assert!(
        !project_only_rendered
            .text
            .contains("PROGRAMMER_ACTIVE_MARKER")
    );

    db.cleanup().await.expect("cleanup");
}
