//! Deterministic post-run and design-approval knowledge proposal extraction (P9-09).
//!
//! Proposals are always inserted as `Proposed` with `origin = 'proposal'`; only a human can
//! approve them into active knowledge. Extraction is bounded, redacted and secret-scanned through
//! the shared core knowledge validator; invalid/empty extracts are skipped rather than failing
//! the source run or decision transaction.

use atrium_contracts::orchestrator::FutureRule;
use atrium_contracts::worker::RunTaskResult;
use atrium_core::knowledge::{
    CitationKind, KnowledgeCaps, KnowledgeCitation, KnowledgeDocumentDraft, KnowledgeScope,
    ValidatedKnowledgeDocument, validate_proposal_draft,
};
use atrium_core::redaction::RedactionConfig;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use sqlx::{Postgres, Transaction};
use time::OffsetDateTime;
use uuid::Uuid;

use crate::knowledge::{HistoryInsert, insert_history};
use crate::queue::tx::{NewEvent, append_event_in_tx, record_audit_in_tx};
use crate::queue::{QueueActor, QueueError, TaskRecord};

fn redact_text(input: &str) -> String {
    RedactionConfig::default().redact_text(input)
}

fn truncate_utf8_bytes(input: &str, max_bytes: usize) -> String {
    if input.len() <= max_bytes {
        return input.to_owned();
    }
    let mut end = max_bytes;
    while end > 0 && !input.is_char_boundary(end) {
        end -= 1;
    }
    input[..end].trim_end().to_owned()
}

fn bounded_redacted(input: &str, max_chars: usize, max_bytes: usize) -> String {
    let redacted = redact_text(input);
    let trimmed = redacted.trim();
    let bounded: String = trimmed.chars().take(max_chars).collect();
    truncate_utf8_bytes(&bounded, max_bytes)
}

fn stable_key(prefix: &str, id: Uuid) -> String {
    let simple = id.simple().to_string();
    format!("{prefix}-{}", &simple[..12])
}

struct ProposalInsert<'a> {
    project_id: Uuid,
    team_id: Option<Uuid>,
    stable_key: &'a str,
    scope: KnowledgeScope,
    role_key: Option<&'a str>,
    title: &'a str,
    summary: Option<&'a str>,
    body: &'a str,
    citations: Value,
    content_bytes: i64,
    content_hash: &'a str,
    source_run_id: Option<Uuid>,
    source_design_decision_id: Option<Uuid>,
    created_by: Option<Uuid>,
    actor_label: &'a str,
    actor_account_id: Option<Uuid>,
    provenance: Value,
    event_payload: Value,
    now: OffsetDateTime,
}

#[allow(clippy::too_many_lines)]
async fn insert_proposal_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    input: ProposalInsert<'_>,
) -> Result<Option<Uuid>, QueueError> {
    if input.source_run_id.is_some() || input.source_design_decision_id.is_some() {
        let existing: Option<Uuid> = sqlx::query_scalar(
            "SELECT id FROM knowledge_documents WHERE project_id = $1 \
             AND ((source_run_id IS NOT NULL AND source_run_id = $2) \
               OR (source_design_decision_id IS NOT NULL AND source_design_decision_id = $3)) \
             LIMIT 1",
        )
        .bind(input.project_id)
        .bind(input.source_run_id)
        .bind(input.source_design_decision_id)
        .fetch_optional(tx.as_mut())
        .await
        .map_err(QueueError::Database)?;
        if existing.is_some() {
            return Ok(existing);
        }
    }
    let document_id = Uuid::now_v7();
    let caps = crate::knowledge::model::caps_metadata();
    sqlx::query(
        "INSERT INTO knowledge_documents ( \
            id, project_id, team_id, stable_key, scope, role_key, status, origin, title, summary, \
            body, citations, content_bytes, content_hash, caps, version, created_by, revision, \
            source_run_id, source_design_decision_id, created_at, updated_at \
         ) VALUES ( \
            $1, $2, $3, $4, $5, $6, 'proposed', 'proposal', $7, $8, $9, $10, $11, $12, $13, 1, \
            $14, 1, $15, $16, $17, $17 \
         )",
    )
    .bind(document_id)
    .bind(input.project_id)
    .bind(input.team_id)
    .bind(input.stable_key)
    .bind(input.scope.as_str())
    .bind(input.role_key)
    .bind(input.title)
    .bind(input.summary)
    .bind(input.body)
    .bind(input.citations)
    .bind(i32::try_from(input.content_bytes).unwrap_or(i32::MAX))
    .bind(input.content_hash)
    .bind(caps)
    .bind(input.created_by)
    .bind(input.source_run_id)
    .bind(input.source_design_decision_id)
    .bind(input.now)
    .execute(tx.as_mut())
    .await
    .map_err(QueueError::Database)?;

    insert_history(
        tx,
        HistoryInsert {
            document_id,
            project_id: input.project_id,
            action: "proposed",
            status_after: "proposed",
            version: 1,
            actor_type: if input.actor_account_id.is_some() {
                "user"
            } else {
                "system"
            },
            actor_id: input
                .actor_account_id
                .map_or_else(|| input.actor_label.to_owned(), |id| id.to_string()),
            actor_account_id: input.actor_account_id,
            provenance: input.provenance.clone(),
            supersedes_id: None,
            superseded_by: None,
            note: None,
            now: input.now,
        },
    )
    .await
    .map_err(|_| QueueError::Internal("knowledge history insert failed"))?;

    let mut payload = input.event_payload;
    if let Some(object) = payload.as_object_mut() {
        object.insert("document_id".to_owned(), json!(document_id));
        object.insert("stable_key".to_owned(), json!(input.stable_key));
        object.insert("scope".to_owned(), json!(input.scope.as_str()));
        object.insert("role_key".to_owned(), json!(input.role_key));
        object.insert("title".to_owned(), json!(input.title));
        object.insert("status".to_owned(), json!("proposed"));
        object.insert("version".to_owned(), json!(1));
    }
    let event = NewEvent::new(
        "knowledge.proposed",
        Some(input.project_id),
        QueueActor::System,
        payload.clone(),
        input.now,
    )
    .with_resource("knowledge_document", document_id.to_string(), Some(1));
    append_event_in_tx(tx, &event).await?;

    let mut audit_metadata = input.provenance;
    if let Some(object) = audit_metadata.as_object_mut() {
        object.insert("document_id".to_owned(), json!(document_id));
        object.insert("stable_key".to_owned(), json!(input.stable_key));
        object.insert("scope".to_owned(), json!(input.scope.as_str()));
        object.insert("role_key".to_owned(), json!(input.role_key));
        object.insert("version".to_owned(), json!(1));
    }
    record_audit_in_tx(
        tx,
        QueueActor::System,
        "knowledge.proposed",
        Some(input.project_id),
        "knowledge_document",
        document_id,
        audit_metadata,
    )
    .await?;
    Ok(Some(document_id))
}

/// Validate the entire set before allowing a single proposal or child to be written.
/// Only the citation contains the literal source; approved prompts use the condition and rule.
pub(crate) async fn prepare_goal_rules(
    tx: &mut Transaction<'_, Postgres>,
    task: &TaskRecord,
    run_id: Uuid,
    rules: &[FutureRule],
) -> Result<Option<Vec<ValidatedKnowledgeDocument>>, QueueError> {
    if rules.is_empty() {
        return Ok(Some(Vec::new()));
    }
    let active: Vec<String> = sqlx::query_scalar(
        "SELECT key FROM roles WHERE project_id=$1 AND status='active'
         AND (team_id IS NULL OR team_id=$2)",
    )
    .bind(task.project_id)
    .bind(task.team_id)
    .fetch_all(tx.as_mut())
    .await?;
    let mut documents = Vec::new();
    for rule in rules {
        let quote = rule.source.trim();
        if ![
            task.title.as_str(),
            task.description.as_str(),
            task.acceptance_criteria.as_deref().unwrap_or_default(),
        ]
        .iter()
        .any(|text| text.contains(quote))
            || [quote, rule.applies_to.as_str(), rule.rule.as_str()]
                .into_iter()
                .any(|text| redact_text(text) != text)
        {
            return Ok(None);
        }
        for target in &rule.targets {
            let (scope, role_key) = if target == "project" {
                (KnowledgeScope::Project, None)
            } else if active.contains(target) {
                (KnowledgeScope::Role, Some(target.clone()))
            } else {
                return Ok(None);
            };
            let identity = json!([target, rule.applies_to.trim(), rule.rule.trim()]).to_string();
            let digest = format!("{:x}", Sha256::digest(identity.as_bytes()));
            let draft = KnowledgeDocumentDraft {
                stable_key: Some(format!("goal-rule-{}", &digest[..40])),
                scope,
                role_key,
                title: rule.applies_to.trim().to_owned(),
                summary: None,
                body: rule.rule.trim().to_owned(),
                citations: vec![
                    KnowledgeCitation {
                        kind: CitationKind::Task,
                        reference: task.id.to_string(),
                        label: Some(quote.to_owned()),
                    },
                    KnowledgeCitation {
                        kind: CitationKind::Run,
                        reference: run_id.to_string(),
                        label: None,
                    },
                ],
            };
            let Ok(validated) =
                atrium_core::knowledge::validate_document_fields(&draft, &KnowledgeCaps::default())
            else {
                return Ok(None);
            };
            documents.push(validated);
        }
    }
    Ok(Some(documents))
}

/// Reuse equivalent proposals within the same team, including earlier human decisions.
/// No generated guidance can change the trusted guidelines or activate itself.
pub(crate) async fn propose_goal_rules(
    tx: &mut Transaction<'_, Postgres>,
    task: &TaskRecord,
    run_id: Uuid,
    documents: &[ValidatedKnowledgeDocument],
    now: OffsetDateTime,
) -> Result<Vec<Uuid>, QueueError> {
    if documents.is_empty() {
        return Ok(Vec::new());
    }
    // Two independent plans can finish concurrently. Serialize only proposal deduplication
    // within this project; do not rely on the unique index for already-active documents.
    sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended($1, 0))")
        .bind(format!("goal-rules:{}", task.project_id))
        .execute(tx.as_mut())
        .await?;
    let mut ids = Vec::new();
    for doc in documents {
        let key = doc
            .stable_key
            .as_deref()
            .ok_or(QueueError::Internal("missing rule key"))?;
        // A human revision retains its predecessor's stable key. Match the actual
        // condition and action, then verify the family came from a planning run.
        let existing: Option<Uuid> = sqlx::query_scalar(
            "SELECT d.id FROM knowledge_documents d
             WHERE d.project_id=$1 AND d.team_id IS NOT DISTINCT FROM $2
               AND d.scope=$3 AND d.role_key IS NOT DISTINCT FROM $4
               AND d.stable_key LIKE 'goal-rule-%' AND d.title=$5 AND d.body=$6
               AND EXISTS (SELECT FROM knowledge_documents root
                   JOIN goal_rule_sources s ON s.document_id=root.id
                   WHERE root.project_id=d.project_id AND root.team_id IS NOT DISTINCT FROM d.team_id
                     AND root.stable_key=d.stable_key AND root.scope=d.scope
                     AND root.role_key IS NOT DISTINCT FROM d.role_key)
             ORDER BY (d.status='active') DESC, d.created_at DESC, d.id DESC LIMIT 1",
        )
        .bind(task.project_id)
        .bind(task.team_id)
        .bind(doc.scope.as_str())
        .bind(&doc.role_key)
        .bind(&doc.title)
        .bind(&doc.body)
        .fetch_optional(tx.as_mut())
        .await?;
        let id = if let Some(id) = existing {
            id
        } else {
            let metadata = json!({"source":"goal_rule","path":"goal_rule","task_id":task.id,"source_run_id":run_id});
            insert_proposal_in_tx(
                tx,
                ProposalInsert {
                    project_id: task.project_id,
                    team_id: task.team_id,
                    stable_key: key,
                    scope: doc.scope,
                    role_key: doc.role_key.as_deref(),
                    title: &doc.title,
                    summary: None,
                    body: &doc.body,
                    citations: json!(doc.citations),
                    content_bytes: i64::try_from(doc.content_bytes)
                        .map_err(|_| QueueError::Internal("goal rule size"))?,
                    content_hash: &doc.content_hash,
                    source_run_id: None,
                    source_design_decision_id: None,
                    created_by: None,
                    actor_label: "orchestrator_planning",
                    actor_account_id: None,
                    provenance: metadata.clone(),
                    event_payload: metadata,
                    now,
                },
            )
            .await?
            .ok_or(QueueError::Internal("goal rule insert"))?
        };
        let quote = doc
            .citations
            .iter()
            .find(|c| c.kind == CitationKind::Task)
            .and_then(|c| c.label.as_deref())
            .ok_or(QueueError::Internal("missing rule citation"))?;
        sqlx::query("INSERT INTO goal_rule_sources(run_id,document_id,source_quote) VALUES ($1,$2,$3) ON CONFLICT DO NOTHING")
            .bind(run_id).bind(id).bind(quote).execute(tx.as_mut()).await?;
        ids.push(id);
    }
    Ok(ids)
}

/// Proposes a human-reviewable learning document from a successful run summary and reviewer
/// evidence. Returns `Ok(None)` when there is no meaningful extract or validation rejects it.
///
/// # Errors
///
/// Returns queue/database errors from persistence, history, event or audit writes.
#[allow(clippy::too_many_lines)]
pub(crate) async fn propose_run_learning_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    task: &TaskRecord,
    run_id: Uuid,
    run_attempt: u32,
    result: &RunTaskResult,
    now: OffsetDateTime,
) -> Result<Option<Uuid>, QueueError> {
    let agent_summary = result
        .summary
        .as_deref()
        .map(str::trim)
        .filter(|text| !text.is_empty());
    let reviewer_summary = result
        .reviewer
        .as_ref()
        .and_then(|reviewer| reviewer.summary.as_deref())
        .map(str::trim)
        .filter(|text| !text.is_empty());
    let reviewer_feedback = result
        .reviewer
        .as_ref()
        .and_then(|reviewer| reviewer.feedback.as_deref())
        .map(str::trim)
        .filter(|text| !text.is_empty());
    if agent_summary.is_none() && reviewer_summary.is_none() && reviewer_feedback.is_none() {
        return Ok(None);
    }
    // Validate/dedupe before using raw IDs in citations.
    let stable = stable_key("run-learning", run_id);
    let existing: Option<Uuid> = sqlx::query_scalar(
        "SELECT id FROM knowledge_documents WHERE project_id = $1 AND source_run_id = $2 LIMIT 1",
    )
    .bind(task.project_id)
    .bind(run_id)
    .fetch_optional(tx.as_mut())
    .await
    .map_err(QueueError::Database)?;
    if let Some(existing) = existing {
        return Ok(Some(existing));
    }

    let role_key = task
        .role_key
        .as_deref()
        .filter(|key| atrium_core::knowledge::is_canonical_role_key(key))
        .map(str::to_owned);
    let (scope, role_key) = if let Some(role_key) = role_key {
        (KnowledgeScope::Role, Some(role_key))
    } else {
        (KnowledgeScope::Project, None)
    };

    let title = bounded_redacted(
        &format!("Run learning: {}", task.title),
        200,
        KnowledgeCaps::default().max_title_bytes,
    );
    let summary = agent_summary
        .or(reviewer_summary)
        .map(|text| bounded_redacted(text, 1024, KnowledgeCaps::default().max_summary_bytes))
        .filter(|text| !text.is_empty());
    let mut body_lines = vec![format!("Task: {}", bounded_redacted(&task.title, 300, 600))];
    if let Some(summary) = agent_summary {
        body_lines.push(format!(
            "Agent summary:\n{}",
            bounded_redacted(summary, 2_000, 4_000)
        ));
    }
    if let Some(summary) = reviewer_summary {
        body_lines.push(format!(
            "Reviewer summary:\n{}",
            bounded_redacted(summary, 1_000, 2_000)
        ));
    }
    if let Some(feedback) = reviewer_feedback {
        body_lines.push(format!(
            "Reviewer feedback:\n{}",
            bounded_redacted(feedback, 1_000, 2_000)
        ));
    }
    body_lines.push(format!(
        "Verification: passed (exit code {}). Run attempt {}.",
        result
            .verify
            .as_ref()
            .and_then(|verify| verify.exit_code)
            .unwrap_or(0),
        run_attempt
    ));
    let body = truncate_utf8_bytes(
        &redact_text(&body_lines.join("\n\n")),
        KnowledgeCaps::default().max_body_bytes,
    );
    if body.trim().is_empty() || title.trim().is_empty() {
        return Ok(None);
    }
    let citations = vec![
        KnowledgeCitation {
            kind: CitationKind::Task,
            reference: task.id.to_string(),
            label: Some("Task".to_owned()),
        },
        KnowledgeCitation {
            kind: CitationKind::Run,
            reference: run_id.to_string(),
            label: Some(format!("Run attempt {run_attempt}")),
        },
    ];
    let draft = KnowledgeDocumentDraft {
        stable_key: Some(stable.clone()),
        scope,
        role_key: role_key.clone(),
        title: title.clone(),
        summary: summary.clone(),
        body: body.clone(),
        citations: citations.clone(),
    };
    let Ok(validated) = validate_proposal_draft(&draft, &KnowledgeCaps::default()) else {
        return Ok(None);
    };
    let citations_json = serde_json::to_value(&validated.citations)
        .map_err(|_| QueueError::Internal("learning citation encoding"))?;
    insert_proposal_in_tx(
        tx,
        ProposalInsert {
            project_id: task.project_id,
            team_id: task.team_id,
            stable_key: &stable,
            scope: validated.scope,
            role_key: validated.role_key.as_deref(),
            title: &validated.title,
            summary: validated.summary.as_deref(),
            body: &validated.body,
            citations: citations_json,
            content_bytes: i64::try_from(validated.content_bytes).unwrap_or(i64::MAX),
            content_hash: &validated.content_hash,
            source_run_id: Some(run_id),
            source_design_decision_id: None,
            created_by: task.created_by,
            actor_label: "run_completion",
            actor_account_id: None,
            provenance: json!({
                "path": "run_learning",
                "source_run_id": run_id.to_string(),
                "task_id": task.id.to_string(),
                "attempt_number": run_attempt,
            }),
            event_payload: json!({
                "source": "run_learning",
                "source_run_id": run_id.to_string(),
                "task_id": task.id.to_string(),
            }),
            now,
        },
    )
    .await
}

/// Proposes a project-scoped design knowledge document from a human design approval.
///
/// # Errors
///
/// Returns queue/database errors from persistence, history, event or audit writes.
#[allow(clippy::too_many_arguments)]
#[allow(clippy::too_many_lines)]
pub(crate) async fn propose_design_learning_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    project_id: Uuid,
    task_id: Option<Uuid>,
    decision_id: Uuid,
    decision_label: &str,
    study_title: &str,
    brief: Option<&str>,
    variant_label: Option<&str>,
    feedback: Option<&str>,
    actor_account_id: Uuid,
    now: OffsetDateTime,
) -> Result<Option<Uuid>, QueueError> {
    let existing: Option<Uuid> = sqlx::query_scalar(
        "SELECT id FROM knowledge_documents \
         WHERE project_id = $1 AND source_design_decision_id = $2 LIMIT 1",
    )
    .bind(project_id)
    .bind(decision_id)
    .fetch_optional(tx.as_mut())
    .await
    .map_err(QueueError::Database)?;
    if let Some(existing) = existing {
        return Ok(Some(existing));
    }
    let stable = stable_key("design-learning", decision_id);
    let caps = KnowledgeCaps::default();
    let title = bounded_redacted(
        &format!("Design decision: {study_title}"),
        200,
        caps.max_title_bytes,
    );
    let summary = feedback
        .or(variant_label)
        .map(|text| bounded_redacted(text, 1024, caps.max_summary_bytes))
        .filter(|text| !text.is_empty());
    let mut body_lines = vec![
        format!("Decision: {decision_label}"),
        format!("Study: {}", bounded_redacted(study_title, 300, 600)),
    ];
    if let Some(brief) = brief.filter(|text| !text.trim().is_empty()) {
        body_lines.push(format!("Brief:\n{}", bounded_redacted(brief, 2_000, 4_000)));
    }
    if let Some(variant) = variant_label.filter(|text| !text.trim().is_empty()) {
        body_lines.push(format!(
            "Approved variant: {}",
            bounded_redacted(variant, 300, 600)
        ));
    }
    if let Some(feedback) = feedback.filter(|text| !text.trim().is_empty()) {
        body_lines.push(format!(
            "Human decision note:\n{}",
            bounded_redacted(feedback, 1_000, 2_000)
        ));
    }
    let body = truncate_utf8_bytes(&redact_text(&body_lines.join("\n\n")), caps.max_body_bytes);
    if body.trim().is_empty() || title.trim().is_empty() {
        return Ok(None);
    }
    let citations = vec![match task_id {
        Some(task) => KnowledgeCitation {
            kind: CitationKind::Task,
            reference: task.to_string(),
            label: Some("Design study task".to_owned()),
        },
        None => KnowledgeCitation {
            kind: CitationKind::Project,
            reference: project_id.to_string(),
            label: Some("Design study project".to_owned()),
        },
    }];
    let draft = KnowledgeDocumentDraft {
        stable_key: Some(stable.clone()),
        scope: KnowledgeScope::Project,
        role_key: None,
        title: title.clone(),
        summary: summary.clone(),
        body: body.clone(),
        citations: citations.clone(),
    };
    let Ok(validated) = validate_proposal_draft(&draft, &caps) else {
        return Ok(None);
    };
    let citations_json = serde_json::to_value(&validated.citations)
        .map_err(|_| QueueError::Internal("design learning citation encoding"))?;
    insert_proposal_in_tx(
        tx,
        ProposalInsert {
            project_id,
            team_id: None,
            stable_key: &stable,
            scope: validated.scope,
            role_key: validated.role_key.as_deref(),
            title: &validated.title,
            summary: validated.summary.as_deref(),
            body: &validated.body,
            citations: citations_json,
            content_bytes: i64::try_from(validated.content_bytes).unwrap_or(i64::MAX),
            content_hash: &validated.content_hash,
            source_run_id: None,
            source_design_decision_id: Some(decision_id),
            created_by: Some(actor_account_id),
            actor_label: "design_approval",
            actor_account_id: Some(actor_account_id),
            provenance: json!({
                "path": "design_approval",
                "source_design_decision_id": decision_id.to_string(),
                "task_id": task_id,
                "study_title": bounded_redacted(study_title, 200, 400),
            }),
            event_payload: json!({
                "source": "design_approval",
                "source_design_decision_id": decision_id.to_string(),
                "task_id": task_id,
            }),
            now,
        },
    )
    .await
}
