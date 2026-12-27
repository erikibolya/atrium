//! The human decision and its selected snapshot are immutable. References
//! used by the linked implementation can be repaired by a verified rebuild.

use atrium_contracts::design::{DesignHandoffEventPayload, DesignHandoffId};
use atrium_contracts::ids::{DesignDecisionId, DesignStudyId, DesignVariantId, TaskId};
use atrium_contracts::preview::PreviewArtifactRole;
use atrium_core::TaskStatus;
use atrium_core::design::{HandoffReferenceInput, handoff_reference_lines};
use serde_json::{Value, json};
use sqlx::{Postgres, Row, Transaction};
use time::OffsetDateTime;
use uuid::Uuid;

use super::artifacts::{Inspection, PublishedVariant, load_project_artifact};
use super::model::VariantRecord;
use super::worker::render_artifact_kind_label;
use crate::artifacts::{ArtifactRecord, ArtifactStore};
use crate::preview::serving::reference_ids;
use crate::queue::tx::enqueue_admitted_run_task_in_tx;
use crate::queue::{
    EnqueueRunTaskRequest, NewEvent, QueueActor, QueueError, TaskRecord, TaskTransitionInput,
    append_event_in_tx, lock_task_in_tx, transition_task_in_tx,
};

mod recovery;
pub(crate) use recovery::{after_failed_rebuild, reconcile, suspend, try_lock_admission};

pub(crate) const UNAVAILABLE: &str = "The approved design references are unavailable. Restore the preview in Design before continuing.";
pub(crate) const CHANGED: &str = "The approved design references changed. Verify and review the implementation against the current preview.";

/// Only byte-equivalent replacements may reuse an existing review. Rebuilding
/// is a temporary exclusion; a missing file is a durable recovery request.
pub(crate) enum Evidence {
    Eligible(Option<Verified>),
    Missing,
    Rebuilding,
    /// The current files cannot authorize the old review, but must still
    /// survive publication of a replacement builder command.
    Changed(crate::artifacts::VerifiedFiles),
}

/// Keep the prompt inputs and run fingerprint from the same locked snapshot.
pub(crate) struct Verified {
    pub hash: String,
    pub references: Vec<HandoffReferenceInput>,
    pub files: crate::artifacts::VerifiedFiles,
    pending: bool,
}

impl Evidence {
    /// The caller's acceptance request predates the restored publication.
    pub(crate) fn restored(&self) -> bool {
        matches!(self, Self::Eligible(Some(verified)) if verified.pending)
    }

    pub(crate) fn reason(&self) -> Option<&'static str> {
        match self {
            Self::Eligible(_) => None,
            Self::Missing => Some(UNAVAILABLE),
            Self::Changed(_) => Some(CHANGED),
            Self::Rebuilding => Some("Wait for the design preview rebuild to finish."),
        }
    }
}

fn matches_variant(
    variant: &VariantRecord,
    role: PreviewArtifactRole,
    record: &ArtifactRecord,
    origin: Option<(Uuid, Uuid)>,
) -> bool {
    let Some(manifest) = &variant.manifest else {
        // Historical manually attached variants have no renderer command.
        return record.source != "worker" && !variant.metadata.contains_key("generation_job_id");
    };
    let Some(view) = manifest
        .variants
        .iter()
        .find(|view| view.id == variant.variant_key)
    else {
        return false;
    };
    if origin.is_none()
        || origin != record.worker_command_id.zip(record.worker_id)
        || record.source != "worker"
    {
        return false;
    }
    let belongs = |path: &str| {
        manifest.artifacts.iter().any(|entry| {
            entry.path == path
                && entry.sha256.as_str() == record.sha256
                && entry.size_bytes == record.size_bytes
                && entry.mime == record.mime
                && record.kind.as_deref() == Some(render_artifact_kind_label(entry.kind))
        })
    };
    match role {
        PreviewArtifactRole::Preview => {
            variant.preview_artifact_id == Some(record.id) && belongs(&view.preview_path)
        }
        PreviewArtifactRole::Screenshot => {
            variant.screenshot_artifact_id == Some(record.id)
                && view.screenshot_path.as_deref().is_some_and(belongs)
        }
        PreviewArtifactRole::Asset => variant
            .metadata
            .get("artifacts")
            .and_then(Value::as_array)
            .is_some_and(|items| {
                items
                    .iter()
                    .filter(|item| {
                        item["artifact_id"] == record.id.to_string() && item["role"] == "asset"
                    })
                    .all(|item| item["path"].as_str().is_some_and(belongs))
            }),
        PreviewArtifactRole::Manifest => false,
    }
}

pub(super) async fn references(
    tx: &mut Transaction<'_, Postgres>,
    store: &mut Inspection<'_>,
    project: Uuid,
    variant: &VariantRecord,
    now: OffsetDateTime,
) -> Result<Vec<HandoffReferenceInput>, QueueError> {
    let origin = if variant.manifest.is_some() {
        let Some(published) =
            PublishedVariant::load(tx.as_mut(), project, variant.id, store.locked)
                .await?
                .filter(|source| source.matches(variant))
        else {
            return Ok(Vec::new());
        };
        Some((published.command, published.worker))
    } else {
        None
    };
    let mut refs = Vec::new();
    for (role, id) in reference_ids(
        variant.preview_artifact_id,
        variant.screenshot_artifact_id,
        variant.manifest_artifact_id,
        &variant.metadata,
    ) {
        let record = load_project_artifact(tx.as_mut(), store, project, id, now)
            .await?
            .filter(|record| matches_variant(variant, role, record, origin));
        refs.push(HandoffReferenceInput {
            role: role.as_str().to_owned(),
            artifact_id: id.to_string(),
            missing: record.is_none(),
            sha256: record.as_ref().map(|r| r.sha256.clone()),
            kind: record.and_then(|r| r.kind),
        });
    }
    Ok(refs)
}

pub(super) fn summary(refs: &[HandoffReferenceInput]) -> Value {
    Value::Array(
        refs.iter()
            .map(|item| {
                json!({
                    "role":item.role, "artifact_id":item.artifact_id, "sha256":item.sha256,
                    "kind":item.kind, "missing":item.missing,
                })
            })
            .collect(),
    )
}

pub(super) async fn write_references(
    tx: &mut Transaction<'_, Postgres>,
    handoff: Uuid,
    refs: &[HandoffReferenceInput],
) -> Result<(), QueueError> {
    for (ordinal, item) in refs.iter().enumerate().filter(|(_, r)| !r.missing) {
        let id = Uuid::parse_str(&item.artifact_id)
            .map_err(|_| QueueError::CorruptRow("design artifact id"))?;
        sqlx::query(
            "INSERT INTO design_handoff_references (handoff_id,artifact_id,role,ordinal) VALUES ($1,$2,$3,$4)")
            .bind(handoff).bind(id).bind(&item.role)
            .bind(i32::try_from(ordinal).map_err(|_|QueueError::CorruptRow("design reference ordinal"))?)
            .execute(tx.as_mut()).await?;
    }
    Ok(())
}

/// Only used at creation and on the first complete recovery of a waiting
/// handoff. The explicit owner queue endpoint alone can clear the approver.
pub(super) async fn queue_if_approved(
    tx: &mut Transaction<'_, Postgres>,
    task: &TaskRecord,
    handoff: Uuid,
    actor: QueueActor,
    now: OffsetDateTime,
) -> Result<bool, QueueError> {
    if task.status != TaskStatus::Backlog
        || task.pending_approver_id.is_some()
        || task.queue_epoch != 0
    {
        return Ok(false);
    }
    transition_task_in_tx(
        tx,
        &TaskTransitionInput {
            task_id: task.id,
            expected_status: Some(TaskStatus::Backlog),
            expected_revision: Some(task.revision),
            to: TaskStatus::Ready,
            reason: Some("design_handoff".to_owned()),
            attempt_budget: None,
            actor,
            now,
        },
    )
    .await?;
    if crate::queue::evidence::held(tx, task).await?.is_some()
        || !try_lock_admission(tx, task).await?
    {
        return Ok(false);
    }
    match enqueue_admitted_run_task_in_tx(
        tx,
        &EnqueueRunTaskRequest {
            task_id: task.id,
            idempotency_key: Some(format!("design.handoff.run:{}:{handoff}", task.id)),
            payload: json!({"source":"design_handoff","handoff_id":handoff}),
            priority: None,
            actor,
            now,
        },
    )
    .await
    {
        Ok(_) => Ok(true),
        Err(QueueError::BudgetUnavailable(_)) => Ok(false),
        Err(error) => Err(error),
    }
}

/// The server hashes the approved selection and the manifest's role, path and
/// content. A new storage ID, path ordering or command ID alone is harmless.
fn fingerprint(
    id: Uuid,
    variant: &VariantRecord,
    review: &Value,
    refs: &[HandoffReferenceInput],
) -> Result<String, QueueError> {
    let mut files = Vec::new();
    if let Some(manifest) = &variant.manifest {
        let view = manifest
            .variants
            .iter()
            .find(|view| view.id == variant.variant_key)
            .ok_or(QueueError::CorruptRow("design variant"))?;
        for path in &view.artifact_paths {
            let entry = manifest
                .artifacts
                .iter()
                .find(|entry| &entry.path == path)
                .ok_or(QueueError::CorruptRow("design artifact"))?;
            let role = if *path == view.preview_path {
                "preview"
            } else if view.screenshot_path.as_ref() == Some(path) {
                "screenshot"
            } else {
                path.as_str()
            };
            files.push((
                role,
                render_artifact_kind_label(entry.kind),
                entry.mime.as_str(),
                entry.sha256.as_str(),
            ));
        }
    } else {
        // Historical manual variants have no manifest or rebuild plan.
        for item in refs {
            files.push((
                item.role.as_str(),
                item.kind.as_deref().unwrap_or_default(),
                item.artifact_id.as_str(),
                item.sha256.as_deref().unwrap_or_default(),
            ));
        }
    }
    files.sort_unstable();
    let bytes = serde_json::to_vec(&json!([
        id,
        review["design_decision_id"],
        variant.study_id,
        variant.round_id,
        variant.id,
        variant.variant_key,
        variant.name,
        variant.viewport,
        variant.route,
        variant.theme,
        files
    ]))
    .map_err(|_| QueueError::Internal("design evidence encoding"))?;
    Ok(crate::artifacts::sha256_hex(&bytes))
}

/// Call with the task locked. The handoff, selected variant, persisted review
/// references and live artifact rows must all identify the same evidence.
pub(crate) async fn check(
    tx: &mut Transaction<'_, Postgres>,
    store: Option<&ArtifactStore>,
    task: &TaskRecord,
    run: Option<Uuid>,
    now: OffsetDateTime,
) -> Result<Evidence, QueueError> {
    // Older handoffs only pointed from the decision to the task. An absent
    // or ambiguous backlink cannot exempt such work from the evidence gate.
    if broken_link(tx, task.id).await? {
        suspend(tx, task.id, now).await?;
        return Ok(Evidence::Missing);
    }
    let Some(id) = task.design_handoff_id else {
        return Ok(Evidence::Eligible(None));
    };
    let Some(store) = store else {
        // A running command still needs a durable receipt and a refund when
        // storage is unavailable. Leave it on hold until the server can check.
        if task.status == TaskStatus::Running {
            hold(tx, task, now).await?;
        }
        return Ok(Evidence::Missing);
    };
    if sqlx::query_scalar::<_,bool>(
        "SELECT EXISTS(SELECT FROM design_handoffs h JOIN preview_rebuild_jobs b ON b.variant_id=h.variant_id
           WHERE h.id=$1 AND b.state IN ('queued','running'))")
        .bind(id).fetch_one(tx.as_mut()).await? {
        return Ok(Evidence::Rebuilding)
    }
    let Some(verified) =
        verified_evidence(tx, &mut Inspection::locked(Some(store)), task, id, now).await?
    else {
        hold(tx, task, now).await?;
        return Ok(Evidence::Missing);
    };
    if let Some(run) = run {
        let claimed: Option<String> =
            sqlx::query_scalar("SELECT design_review_sha256 FROM runs WHERE id=$1 AND task_id=$2")
                .bind(run)
                .bind(task.id)
                .fetch_one(tx.as_mut())
                .await?;
        if claimed.as_ref() != Some(&verified.hash) {
            return Ok(Evidence::Changed(verified.files));
        }
    }
    if verified.pending {
        recovery::resume_original(tx, task, id, now).await?;
    }
    Ok(Evidence::Eligible(Some(verified)))
}

/// Diagnostic reads never acquire task/artifact locks or create holds.
pub(crate) async fn variant_waiting(
    state: &crate::AppState,
    project: Uuid,
    variant: Uuid,
    now: OffsetDateTime,
) -> Result<bool, QueueError> {
    let mut tx = state.pool().begin().await?;
    sqlx::query("SET TRANSACTION ISOLATION LEVEL REPEATABLE READ, READ ONLY")
        .execute(tx.as_mut())
        .await?;
    let task: Option<Uuid> = sqlx::query_scalar(
        "SELECT implementation_task_id FROM design_handoffs WHERE project_id=$1 AND variant_id=$2",
    )
    .bind(project)
    .bind(variant)
    .fetch_optional(tx.as_mut())
    .await?;
    let pending = if let Some(task) = task {
        waiting(&mut tx, Some(state.artifact_store()), task, now).await?
    } else {
        false
    };
    tx.commit().await?;
    Ok(pending)
}

pub(crate) async fn waiting(
    tx: &mut Transaction<'_, Postgres>,
    store: Option<&ArtifactStore>,
    task_id: Uuid,
    now: OffsetDateTime,
) -> Result<bool, QueueError> {
    let Some(store) = store else { return Ok(true) };
    let Some(task) = crate::queue::load_task_in_tx(tx, task_id).await? else {
        return Ok(true);
    };
    task_waiting(tx, &mut Inspection::snapshot(store), &task, now).await
}

pub(super) async fn task_waiting(
    tx: &mut Transaction<'_, Postgres>,
    inspection: &mut Inspection<'_>,
    task: &TaskRecord,
    now: OffsetDateTime,
) -> Result<bool, QueueError> {
    if held(tx, task).await? {
        return Ok(true);
    }
    let Some(id) = task.design_handoff_id else {
        return Ok(false);
    };
    Ok(verified_evidence(tx, inspection, task, id, now)
        .await?
        .is_none())
}

/// Check the live links, the complete publication and its files together.
/// A completed rebuild may supply a baseline for recovery even when the
/// current links are damaged. Only intact links can satisfy a new request.
pub(crate) async fn verified_variant(
    tx: &mut Transaction<'_, Postgres>,
    inspection: &mut Inspection<'_>,
    project: Uuid,
    study_id: Uuid,
    variant_id: Uuid,
    now: OffsetDateTime,
) -> Result<Option<(VariantRecord, Vec<HandoffReferenceInput>)>, QueueError> {
    let variant = match super::service::load_variant_in_tx(tx, study_id, variant_id, false).await {
        Ok(Some(variant)) => variant,
        Ok(None) | Err(QueueError::CorruptRow(_)) => return Ok(None),
        Err(error) => return Err(error),
    };
    let refs = references(tx, inspection, project, &variant, now).await?;
    if !refs.iter().any(|r| r.role == "preview") || refs.iter().any(|r| r.missing) {
        return Ok(None);
    }
    Ok(Some((variant, refs)))
}

async fn verified_evidence(
    tx: &mut Transaction<'_, Postgres>,
    store: &mut Inspection<'_>,
    task: &TaskRecord,
    id: Uuid,
    now: OffsetDateTime,
) -> Result<Option<Verified>, QueueError> {
    // Keep the entire approved selection stable until both prompts and the
    // run fingerprint are persisted. Diagnostics use a read-only snapshot.
    let sql = format!(
        "SELECT h.study_id,h.variant_id,t.design_review_refs
         FROM design_handoffs h JOIN tasks t ON t.id=h.implementation_task_id AND t.design_handoff_id=h.id
         JOIN design_decisions d ON d.id=h.decision_id AND d.decision='approve_variant'
              AND d.study_id=h.study_id AND d.variant_id=h.variant_id
         JOIN design_variants v ON v.id=h.variant_id AND v.study_id=h.study_id AND v.round_id=d.round_id
         JOIN design_studies s ON s.id=h.study_id AND s.project_id=h.project_id
         JOIN design_rounds r ON r.id=d.round_id AND r.study_id=s.id AND r.brief_snapshot=s.brief
         WHERE h.id=$1 AND t.id=$2 AND h.project_id=$3 AND t.project_id=h.project_id
           AND t.design_decision_id=h.decision_id AND t.design_study_id=h.study_id AND t.design_variant_id=h.variant_id
           AND s.selected_variant_id=v.id AND s.state='approved' AND v.state='approved'
           AND h.selected_snapshot->>'study_brief'=s.brief AND h.selected_snapshot->>'variant_name'=v.name
           AND s.brief_approved_at IS NOT NULL AND s.brief_approved_by IS NOT NULL
           AND r.state='ready' AND NOT EXISTS(SELECT FROM design_rounds n WHERE n.study_id=s.id AND n.round_number>r.round_number)
           AND t.design_review_refs->>'pending_rebuild'=h.pending_rebuild::text
           AND t.design_review_refs->>'design_handoff_id'=h.id::text
           AND t.design_review_refs->>'design_decision_id'=h.decision_id::text
           AND t.design_review_refs->>'design_study_id'=h.study_id::text
           AND t.design_review_refs->>'design_variant_id'=h.variant_id::text{}",
        store.share()
    );
    let row = sqlx::query(sqlx::AssertSqlSafe(sql))
        .bind(id)
        .bind(task.id)
        .bind(task.project_id)
        .fetch_optional(tx.as_mut())
        .await?;
    let Some(row) = row else { return Ok(None) };
    let study_id: Uuid = row.try_get("study_id")?;
    let variant_id: Uuid = row.try_get("variant_id")?;
    let cached: Value = row.try_get("design_review_refs")?;
    let Some(study) = super::service::load_study(tx.as_mut(), task.project_id, study_id).await?
    else {
        return Ok(None);
    };
    if !super::generation::capture_available(tx, &study, store, now).await? {
        return Ok(None);
    }
    let Some((variant, refs)) =
        verified_variant(tx, store, task.project_id, study_id, variant_id, now).await?
    else {
        return Ok(None);
    };
    let expected = summary(&refs);
    let Some(items) = cached["artifact_refs"].as_array() else {
        return Ok(None);
    };
    if items.len() != refs.len()
        || !expected
            .as_array()
            .is_some_and(|all| all.iter().all(|item| items.contains(item)))
    {
        return Ok(None);
    }
    let sql = format!(
        "SELECT role,artifact_id::text FROM design_handoff_references WHERE handoff_id=$1{}",
        store.share()
    );
    let links: Vec<(String, String)> = sqlx::query_as(sqlx::AssertSqlSafe(sql))
        .bind(id)
        .fetch_all(tx.as_mut())
        .await?;
    if links.len() != refs.len()
        || !refs.iter().all(|r| {
            links
                .iter()
                .any(|(role, id)| *role == r.role && *id == r.artifact_id)
        })
    {
        return Ok(None);
    }
    let hash = fingerprint(id, &variant, &cached, &refs)?;
    Ok(Some(Verified {
        hash,
        references: refs,
        files: store
            .files
            .clone()
            .ok_or(QueueError::CorruptRow("design evidence files"))?,
        pending: cached["pending_rebuild"] == true,
    }))
}

/// Only an actual change emits an event. The original decision and its
/// selection are identical for a file restore and a complete rebuild.
async fn set_pending(
    tx: &mut Transaction<'_, Postgres>,
    task: &TaskRecord,
    id: Uuid,
    pending: bool,
    now: OffsetDateTime,
) -> Result<bool, QueueError> {
    let updated: Option<(Uuid, Uuid, Uuid)> = sqlx::query_as(
        "UPDATE design_handoffs SET pending_rebuild=$4
         WHERE id=$1 AND implementation_task_id=$2 AND project_id=$3 AND pending_rebuild<>$4
         RETURNING study_id,variant_id,decision_id",
    )
    .bind(id)
    .bind(task.id)
    .bind(task.project_id)
    .bind(pending)
    .fetch_optional(tx.as_mut())
    .await?;
    let Some((study, variant, decision)) = updated else {
        return Ok(false);
    };
    let payload = serde_json::to_value(DesignHandoffEventPayload {
        handoff_id: DesignHandoffId::from_uuid(id),
        study_id: DesignStudyId::from_uuid(study),
        variant_id: DesignVariantId::from_uuid(variant),
        decision_id: DesignDecisionId::from_uuid(decision),
        implementation_task_id: TaskId::from_uuid(task.id),
        pending_rebuild: pending,
    })
    .map_err(|_| QueueError::Internal("design handoff event encoding"))?;
    let (kind, action) = if pending {
        (
            "design.handoff_pending_rebuild",
            "design.handoff.pending_rebuild",
        )
    } else {
        ("design.handoff_restored", "design.handoff.restored")
    };
    let event = NewEvent::new(
        kind,
        Some(task.project_id),
        QueueActor::System,
        payload.clone(),
        now,
    )
    .with_links(Some(task.id), None, None)
    .with_resource("design_handoff", id.to_string(), None);
    append_event_in_tx(tx, &event).await?;
    crate::queue::record_audit_in_tx(
        tx,
        QueueActor::System,
        action,
        Some(task.project_id),
        "design_handoff",
        id,
        payload,
    )
    .await?;
    Ok(true)
}

/// Record one durable, discoverable hold when a previously admitted task
/// loses evidence. A failed queue request never clears an owner's approval.
pub(crate) async fn hold(
    tx: &mut Transaction<'_, Postgres>,
    task: &TaskRecord,
    now: OffsetDateTime,
) -> Result<(), QueueError> {
    let Some(id) = task.design_handoff_id else {
        return Ok(());
    };
    if set_pending(tx, task, id, true, now).await? {
        suspend(tx, task.id, now).await?;
        sqlx::query("UPDATE tasks SET design_review_refs=jsonb_set(design_review_refs,'{pending_rebuild}','true') WHERE id=$1")
            .bind(task.id).execute(tx.as_mut()).await?;
    }
    Ok(())
}

/// Release only an unclaimed whole-run estimate. A running model's usage
/// and its phase reservations must still be settled by completion/recovery.
pub(crate) async fn release_estimate(
    tx: &mut Transaction<'_, Postgres>,
    task: Uuid,
    now: OffsetDateTime,
) -> Result<(), QueueError> {
    crate::budgets::gate::release_reservations_for_scope_in_tx(
        tx,
        Some(task),
        None,
        "released",
        now,
    )
    .await?;
    Ok(())
}

pub(crate) async fn held(
    tx: &mut Transaction<'_, Postgres>,
    task: &TaskRecord,
) -> Result<bool, QueueError> {
    Ok(sqlx::query_scalar(
        "SELECT EXISTS(SELECT FROM design_implementation_holds WHERE task_id=$1)",
    )
    .bind(task.id)
    .fetch_one(tx.as_mut())
    .await?)
}

pub(crate) async fn broken_link(
    tx: &mut Transaction<'_, Postgres>,
    task: Uuid,
) -> Result<bool, QueueError> {
    Ok(sqlx::query_scalar(
        "SELECT EXISTS(SELECT FROM design_implementation_holds WHERE task_id=$1 AND broken_link)",
    )
    .bind(task)
    .fetch_one(tx.as_mut())
    .await?)
}

fn previous_lines(review: &Value) -> Option<String> {
    let mut refs = vec![];
    for item in review["artifact_refs"].as_array()? {
        refs.push(HandoffReferenceInput {
            role: item["role"].as_str()?.to_owned(),
            artifact_id: item["artifact_id"].as_str()?.to_owned(),
            sha256: item["sha256"].as_str().map(str::to_owned),
            kind: None,
            missing: item["missing"].as_bool()?,
        });
    }
    Some(handoff_reference_lines(&refs))
}

/// Never infer an empty suffix from an arbitrary description. Its entire
/// text must still match the server-generated text in that case.
fn repair_description(task: &mut TaskRecord, review: &mut Value, refs: &[HandoffReferenceInput]) {
    let Some(lines) = previous_lines(review) else {
        return;
    };
    let generated = review["generated_description_sha256"]
        == crate::artifacts::sha256_hex(task.description.as_bytes());
    let prefix = if lines.is_empty() {
        if !generated || !task.description.ends_with('\n') {
            return;
        }
        task.description.as_str()
    } else {
        let Some(prefix) = task.description.trim_end().strip_suffix(lines.trim_end()) else {
            return;
        };
        if !prefix.ends_with('\n') {
            return;
        }
        prefix
    };
    let text = format!("{prefix}{}", handoff_reference_lines(refs));
    if text.chars().count() <= 16_000 {
        if generated {
            review["generated_description_sha256"] =
                json!(crate::artifacts::sha256_hex(text.as_bytes()));
        }
        task.description = text;
    }
}

/// Serialize rebuild admission with claims. A worker can already have
/// advanced Git even if its lease expired and a replacement is queued.
pub(crate) async fn guard_rebuild(
    tx: &mut Transaction<'_, Postgres>,
    project: Uuid,
    variant: Uuid,
) -> Result<(), QueueError> {
    let task: Option<Uuid> = sqlx::query_scalar(
        "SELECT t.id FROM design_handoffs h JOIN tasks t ON t.id=h.implementation_task_id
         WHERE h.project_id=$1 AND h.variant_id=$2 FOR UPDATE OF t NOWAIT",
    )
    .bind(project)
    .bind(variant)
    .fetch_optional(tx.as_mut())
    .await?;
    if let Some(task) = task
        && crate::queue::tx::merge_in_progress(tx, task).await?
    {
        return Err(QueueError::Conflict(
            "Reconcile the in-progress merge before rebuilding the preview.",
        ));
    }
    Ok(())
}

/// Keep all prior decisions as history. Only a review whose merge has never
/// started may be superseded, with the original attempt refunded exactly once.
pub(crate) async fn invalidate_review(
    tx: &mut Transaction<'_, Postgres>,
    task: &TaskRecord,
    run: Uuid,
    reason: &'static str,
    now: OffsetDateTime,
) -> Result<(), QueueError> {
    if task.status != TaskStatus::Review {
        return Err(QueueError::Conflict("The task is not in review."));
    }
    let queued: Vec<Uuid> = sqlx::query_scalar(
        "SELECT id FROM worker_commands WHERE run_id=$1 AND task_id=$2 AND kind='merge_run'
           AND status='queued' ORDER BY id FOR UPDATE NOWAIT",
    )
    .bind(run)
    .bind(task.id)
    .fetch_all(tx.as_mut())
    .await?;
    crate::queue::tx::require_unstarted_merge(tx, &[run]).await?;
    for command in queued {
        crate::queue::cancel_command_in_tx(tx, command, QueueActor::System, now).await?;
    }
    crate::runs::failure::apply_infrastructure_failure_in_tx(
        tx,
        run,
        task.id,
        atrium_core::FailureReason::ArtifactIoFailed,
        None,
        Some(reason),
        atrium_core::RunStatus::Failed,
        QueueActor::System,
        now,
    )
    .await
}

/// An identical publication can retain a pending review. Keep the comparison
/// against the run's original fingerprint independent of any Capture hold.
async fn recheck_rebuilt_review(
    tx: &mut Transaction<'_, Postgres>,
    task: &TaskRecord,
    handoff: Uuid,
    variant: Uuid,
    review: &Value,
    refs: &[HandoffReferenceInput],
    now: OffsetDateTime,
) -> Result<(), QueueError> {
    let current: Option<(Uuid, Option<String>, Uuid)> = sqlx::query_as(
        "SELECT r.id,r.design_review_sha256,h.study_id FROM runs r
         JOIN design_handoffs h ON h.implementation_task_id=r.task_id AND h.id=$2
         WHERE r.task_id=$1 AND r.status IN ('waiting_for_approval','running') FOR UPDATE OF r",
    )
    .bind(task.id)
    .bind(handoff)
    .fetch_optional(tx.as_mut())
    .await?;
    if let Some((run, claimed, study_id)) = current {
        let rebuilt = super::service::load_variant_in_tx(tx, study_id, variant, false)
            .await?
            .ok_or(QueueError::NotFound("rebuilt variant"))?;
        if claimed != Some(fingerprint(handoff, &rebuilt, review, refs)?) {
            invalidate_review(tx, task, run, CHANGED, now).await?;
        }
    }
    Ok(())
}

/// Publish only a complete, verified rebuild. The worker already owns the
/// study and variant. Like the queue, lock the task before writing the handoff.
pub(crate) async fn repair(
    tx: &mut Transaction<'_, Postgres>,
    inspection: &mut Inspection<'_>,
    project: Uuid,
    variant: Uuid,
    refs: &[HandoffReferenceInput],
    now: OffsetDateTime,
) -> Result<Option<Uuid>, QueueError> {
    let link:Option<(Uuid,Uuid)> = sqlx::query_as(
        "SELECT id,implementation_task_id FROM design_handoffs WHERE project_id=$1 AND variant_id=$2")
        .bind(project).bind(variant).fetch_optional(tx.as_mut()).await?;
    let Some((id, task_id)) = link else {
        return Ok(None);
    };
    let Some(mut task) = lock_task_in_tx(tx, task_id).await? else {
        return Ok(None);
    };
    if task.design_handoff_id != Some(id) || task.project_id != project {
        return Err(QueueError::Conflict("Inconsistent design handoff."));
    }
    let (waiting, mut review):(bool,Value)=sqlx::query_as(
        "SELECT h.pending_rebuild AND h.selected_snapshot->>'pending_rebuild'='true',t.design_review_refs
         FROM design_handoffs h JOIN tasks t ON t.id=h.implementation_task_id
         WHERE h.id=$1 AND t.id=$2 AND t.design_variant_id=h.variant_id
           AND t.design_decision_id=h.decision_id AND t.design_study_id=h.study_id FOR UPDATE OF h")
        .bind(id).bind(task_id).fetch_one(tx.as_mut()).await?;
    sqlx::query("DELETE FROM design_handoff_references WHERE handoff_id=$1")
        .bind(id)
        .execute(tx.as_mut())
        .await?;
    write_references(tx, id, refs).await?;
    set_pending(tx, &task, id, false, now).await?;
    let has_plan = crate::acceptance::has_plan(tx, task.id).await?;
    if !has_plan && !matches!(task.status, TaskStatus::Done | TaskStatus::Cancelled) {
        repair_description(&mut task, &mut review, refs);
    }
    review["artifact_refs"] = summary(refs);
    review["pending_rebuild"] = json!(false);
    let revision: i64 = sqlx::query_scalar(
        "UPDATE tasks SET design_review_refs=$2,description=$3,updated_at=$4,revision=revision+1
         WHERE id=$1 RETURNING revision",
    )
    .bind(task_id)
    .bind(&review)
    .bind(&task.description)
    .bind(now)
    .fetch_one(tx.as_mut())
    .await?;
    task.revision = u64::try_from(revision).map_err(|_| QueueError::CorruptRow("task revision"))?;
    if has_plan {
        // Keep the accepted scope and build. Require fresh observations for
        // the repaired evidence before allowing final acceptance.
        sqlx::query(
            "UPDATE goal_acceptance_plans SET requested_revision=$2,requested_at=$3
                     WHERE task_id=$1 AND accepted_at IS NULL AND requested_at IS NOT NULL",
        )
        .bind(task_id)
        .bind(revision)
        .bind(now)
        .execute(tx.as_mut())
        .await?;
    }
    let event = NewEvent::new(
        "task.updated",
        Some(project),
        QueueActor::System,
        json!({"task_id":task_id,"design_handoff_id":id,"pending_rebuild":false}),
        now,
    )
    .with_links(Some(task_id), None, None)
    .with_resource("task", task_id.to_string(), Some(task.revision));
    append_event_in_tx(tx, &event).await?;
    if has_plan {
        return Ok(Some(id));
    }
    // Missing implementation inputs must still retire a superseded review.
    // Both the retry and a first queue admission consult the resulting holds.
    let ready = task.status == TaskStatus::Ready
        && task.pending_approver_id.is_none()
        && task.queue_epoch > 0;
    let eligible = (waiting || ready || task.status == TaskStatus::Review)
        && recovery::can_readmit(tx, inspection, &task, now).await?;
    if task.status == TaskStatus::Review {
        recheck_rebuilt_review(tx, &task, id, variant, &review, refs, now).await?;
    }
    if waiting {
        queue_if_approved(tx, &task, id, QueueActor::System, now).await?;
    }
    if ready && eligible {
        recovery::readmit(tx, &task, now).await?;
    }
    Ok(Some(id))
}
