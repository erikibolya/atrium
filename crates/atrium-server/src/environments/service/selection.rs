//! Short transactions on either side of the provider call. The display
//! revisions are preconditions; the canonical source commits still determine
//! composition identity. No connection or row lock spans the remote build.

use super::{
    BetaCandidateInput, CANDIDATE_COLUMNS, CandidateHistoryEntry, CandidatePreparation,
    CandidateRecord, CoreKind, CoreStatus, CreateCandidateRequest, ENV_COLUMNS,
    EnvironmentCandidateView, EnvironmentError, EnvironmentId, EnvironmentRecord,
    MergedTaskHistoryEntry, ProviderSecretBinding, TaskId, ValidationIssue,
    VerifiedCandidateIdentity, candidate_history_entries, expected_revision_mismatch, json_digest,
    load_merged_task_history_in_tx, normalized_provider_name, prepare_candidate_sources,
    prepare_candidate_sources_in_tx, provider_secret_binding_requirements, validate_beta_candidate,
    verify_frozen_candidate,
};
use crate::api::access::MutationCredential;
use crate::authz::Capability;
use atrium_core::environments::{CandidateStatus, EnvironmentRuleError};
use serde_json::{Value, json};
use sqlx::{PgPool, Postgres, Transaction};
use std::collections::BTreeMap;
use tokio::sync::OnceCell;
use uuid::Uuid;

pub(super) async fn project_slug(
    tx: &mut Transaction<'_, Postgres>,
    project: Uuid,
) -> Result<String, EnvironmentError> {
    sqlx::query_scalar(
        "SELECT slug FROM projects WHERE id=$1 AND deleted_at IS NULL FOR SHARE NOWAIT",
    )
    .bind(project)
    .fetch_optional(tx.as_mut())
    .await?
    .ok_or(EnvironmentError::NotFound)
}

pub(super) async fn target(
    tx: &mut Transaction<'_, Postgres>,
    project: Uuid,
    request: &CreateCandidateRequest,
) -> Result<(String, EnvironmentRecord), EnvironmentError> {
    let slug = project_slug(tx, project).await?;
    let sql = format!(
        "SELECT {ENV_COLUMNS} FROM environments WHERE project_id=$1
           AND (id=$2 OR ($2 IS NULL AND kind='beta'))
         ORDER BY sort_order,id LIMIT 1 FOR SHARE NOWAIT"
    );
    let row = sqlx::query(sqlx::AssertSqlSafe(sql))
        .bind(project)
        .bind(request.environment_id.map(EnvironmentId::as_uuid))
        .fetch_optional(tx.as_mut())
        .await?;
    let Some(row) = row else {
        return Err(if request.environment_id.is_some() {
            EnvironmentError::NotFound
        } else {
            EnvironmentError::Validation(vec![ValidationIssue::body(
                "/environment_id",
                "required",
                "Candidate composition requires a beta environment with a provider.",
            )])
        });
    };
    let env = EnvironmentRecord::from_row(&row)?;
    if expected_revision_mismatch(request.expected_revision, env.revision) {
        return Err(EnvironmentError::RevisionConflict {
            current: env.revision,
        });
    }
    if env.kind != CoreKind::Beta {
        return Err(EnvironmentError::Validation(vec![ValidationIssue::body(
            "/environment_id",
            "invalid_value",
            "Candidate environment must be a beta environment.",
        )]));
    }
    if env.status != CoreStatus::Active {
        return Err(EnvironmentError::Rule(
            atrium_core::environments::EnvironmentRuleError::EnvironmentDisabled,
        ));
    }
    Ok((slug, env))
}

pub(super) struct Evidence {
    pub tasks: BTreeMap<Uuid, (String, u64)>,
    pub reviews: BTreeMap<(Uuid, Uuid), (Uuid, String)>,
}

pub(super) struct History {
    pub tasks: BTreeMap<Uuid, MergedTaskHistoryEntry>,
    pub order: Vec<Uuid>,
    pub entries: Vec<CandidateHistoryEntry>,
}

impl History {
    pub(super) async fn load(
        tx: &mut Transaction<'_, Postgres>,
        project: Uuid,
    ) -> Result<Self, EnvironmentError> {
        let (tasks, order) = load_merged_task_history_in_tx(tx, project).await?;
        let entries = candidate_history_entries(&tasks, &order);
        Ok(Self {
            tasks,
            order,
            entries,
        })
    }
}

pub(super) async fn evidence(
    tx: &mut Transaction<'_, Postgres>,
    project: Uuid,
    task_ids: &[TaskId],
    expected_revisions: Option<&[u64]>,
) -> Result<Evidence, EnvironmentError> {
    let ids: Vec<_> = task_ids.iter().map(|id| id.as_uuid()).collect();
    // FOR UPDATE also excludes new runs/decisions referencing these tasks.
    // Lock existing rows separately, using a fresh snapshot after the parents.
    let rows: Vec<(Uuid, String, i64)> = sqlx::query_as(
        "SELECT id,status,revision FROM tasks WHERE project_id=$1 AND id=ANY($2)
         AND deleted_at IS NULL ORDER BY id FOR UPDATE NOWAIT",
    )
    .bind(project)
    .bind(&ids)
    .fetch_all(tx.as_mut())
    .await?;
    let mut tasks = BTreeMap::new();
    for (id, status, revision) in rows {
        let revision =
            u64::try_from(revision).map_err(|_| EnvironmentError::CorruptRow("task_revision"))?;
        tasks.insert(id, (status, revision));
    }
    for (index, id) in ids.iter().enumerate() {
        let Some((_, revision)) = tasks.get(id) else {
            return Err(EnvironmentError::Validation(vec![ValidationIssue::body(
                format!("/task_ids/{index}"),
                "not_found",
                "Task does not exist in this project.",
            )]));
        };
        if expected_revisions.is_some_and(|expected| expected.get(index) != Some(revision)) {
            return Err(EnvironmentError::RevisionConflict { current: *revision });
        }
    }
    sqlx::query("SELECT id FROM runs WHERE task_id=ANY($1) ORDER BY id FOR SHARE NOWAIT")
        .bind(&ids)
        .execute(tx.as_mut())
        .await?;
    let decisions: Vec<(Uuid, Uuid, Uuid, String)> = sqlx::query_as(
        "SELECT task_id,run_id,id,verdict FROM review_decisions WHERE task_id=ANY($1)
         ORDER BY task_id,run_id,created_at DESC,id DESC FOR SHARE NOWAIT",
    )
    .bind(&ids)
    .fetch_all(tx.as_mut())
    .await?;
    let mut reviews = BTreeMap::new();
    for (task, run, id, verdict) in decisions {
        reviews.entry((task, run)).or_insert((id, verdict));
    }
    Ok(Evidence { tasks, reviews })
}

/// Recheck the grant itself so removal and replacement during the build
/// cannot authorize the earlier call. Unrelated destinations are independent.
pub(super) async fn bindings(
    tx: &mut Transaction<'_, Postgres>,
    env: &EnvironmentRecord,
) -> Result<Vec<(Uuid, ProviderSecretBinding)>, EnvironmentError> {
    grants(tx, env.project_id, &env.provider_config)
        .await?
        .ok_or_else(|| EnvironmentError::Conflict("secret_binding_denied".into()))
}

/// Existing deployments record missing authorization as a provider failure.
/// A busy row is a transaction conflict and must not consume a deployment.
pub(super) async fn provider_bindings(
    tx: &mut Transaction<'_, Postgres>,
    env: &EnvironmentRecord,
) -> Result<Vec<ProviderSecretBinding>, EnvironmentError> {
    Ok(grants(tx, env.project_id, &env.provider_config)
        .await?
        .unwrap_or_default()
        .into_iter()
        .map(|(_, grant)| grant)
        .collect())
}

pub(super) async fn grants(
    tx: &mut Transaction<'_, Postgres>,
    project: Uuid,
    config: &Value,
) -> Result<Option<Vec<(Uuid, ProviderSecretBinding)>>, EnvironmentError> {
    let Ok(requirements) = provider_secret_binding_requirements(config) else {
        return Ok(None);
    };
    let mut result = Vec::new();
    for binding in requirements {
        let grant: Option<(Uuid, Uuid)> = sqlx::query_as(
            "SELECT b.id,b.authorized_by FROM environment_secret_bindings b
             JOIN accounts a ON a.id=b.authorized_by
             WHERE b.project_id=$1 AND b.provider=$2 AND b.secret_ref=$3 AND b.destination=$4
             AND a.status='active' AND a.global_role IN ('owner','admin')
             AND (b.provider<>'push_evidence' OR a.global_role='owner')
             FOR SHARE OF b,a NOWAIT",
        )
        .bind(project)
        .bind(&binding.provider)
        .bind(&binding.secret_ref)
        .bind(&binding.destination)
        .fetch_optional(tx.as_mut())
        .await?;
        let Some((id, authorized_by)) = grant else {
            return Ok(None);
        };
        result.push((
            id,
            ProviderSecretBinding {
                project_id: project,
                provider: binding.provider,
                secret_ref: binding.secret_ref,
                destination: binding.destination,
                authorized_by,
            },
        ));
    }
    Ok(Some(result))
}

fn invalid() -> EnvironmentError {
    EnvironmentError::Rule(EnvironmentRuleError::CandidateCompositionInvalid)
}

/// The immutable creation audit is independent of the mutable candidate row.
/// A lost or overwritten lookup column must not turn a retry into a new build.
pub(super) async fn receipt(
    tx: &mut Transaction<'_, Postgres>,
    project: Uuid,
    digest: &str,
) -> Result<Option<Uuid>, EnvironmentError> {
    let ids: Vec<Uuid> = sqlx::query_scalar(
        "SELECT target_id FROM audit_events WHERE project_id=$1 AND action='environment.candidate_created'
         AND target_type='environment_candidate' AND outcome='success'
         AND metadata->>'request_digest'=$2 LIMIT 2",
    ).bind(project).bind(digest).fetch_all(tx.as_mut()).await?;
    match ids.as_slice() {
        [] => Ok(None),
        [id] => Ok(Some(*id)),
        _ => Err(invalid()),
    }
}

/// The parent is locked FOR UPDATE before this read, excluding new links.
/// Both arrays were frozen in canonical task-id order, independently of
/// the order in which the user selected the tasks or the provider built them.
async fn linked_tasks(
    tx: &mut Transaction<'_, Postgres>,
    stored: &CandidateRecord,
) -> Result<Vec<TaskId>, EnvironmentError> {
    let links: Vec<(Uuid, String)> = sqlx::query_as(
        "SELECT task_id,merge_commit FROM environment_candidate_tasks WHERE candidate_id=$1
         ORDER BY task_id FOR SHARE NOWAIT",
    )
    .bind(stored.id)
    .fetch_all(tx.as_mut())
    .await?;
    check_links(stored, &links)
}

fn check_links(
    stored: &CandidateRecord,
    links: &[(Uuid, String)],
) -> Result<Vec<TaskId>, EnvironmentError> {
    if !matches!(
        stored.status,
        CandidateStatus::Frozen | CandidateStatus::Promoted
    ) || stored.frozen_at.is_none()
    {
        return Err(EnvironmentError::Rule(
            EnvironmentRuleError::CandidateImmutable,
        ));
    }
    let tasks = stored.manifest["tasks"].as_array().ok_or_else(invalid)?;
    if links.is_empty() || links.len() != tasks.len() {
        return Err(EnvironmentError::Rule(
            EnvironmentRuleError::CandidateSelectionGap,
        ));
    }
    links
        .iter()
        .zip(tasks)
        .map(|((id, merge), task)| {
            if task["task_id"] != id.to_string() || task["merge_commit"] != merge.as_str() {
                return Err(invalid());
            }
            Ok(TaskId::from_uuid(*id))
        })
        .collect()
}

/// Run the same task, merge-history and review checks used at freeze time.
/// The revisions in an old manifest describe its creation, so a later
/// metadata-only edit does not alter the evidence or rewrite that manifest.
pub(super) async fn verify_dispatch(
    tx: &mut Transaction<'_, Postgres>,
    environment: &EnvironmentRecord,
    stored: &CandidateRecord,
) -> Result<VerifiedCandidateIdentity, EnvironmentError> {
    if environment.kind != CoreKind::Beta
        || stored.environment_id != Some(environment.id)
        || environment.project_id != stored.project_id
    {
        return Err(invalid());
    }
    let ids = linked_tasks(tx, stored).await?;
    let slug = project_slug(tx, environment.project_id).await?;
    let prepared =
        prepare_candidate_sources_in_tx(tx, slug, environment.clone(), &stored.name, &ids, None)
            .await
            .map_err(|error| match error {
                EnvironmentError::Validation(_) => {
                    EnvironmentError::Rule(EnvironmentRuleError::CandidateTaskUnverified)
                }
                other => other,
            })?;
    verify_inputs(&prepared, stored, &creation(tx, stored).await?)
}

pub(super) async fn verify_replay(
    tx: &mut Transaction<'_, Postgres>,
    prepared: &CandidatePreparation,
    stored: &CandidateRecord,
) -> Result<(), EnvironmentError> {
    linked_tasks(tx, stored).await?;
    verify_inputs(prepared, stored, &creation(tx, stored).await?)?;
    Ok(())
}

/// The request digest deliberately does not include CI results, the provider
/// workflow or display revisions. Pin those independently on the append-only
/// creation audit so editing both copies of a manifest cannot replace them.
pub(super) fn creation_metadata(
    stored: &CandidateRecord,
    prepared: &CandidatePreparation,
) -> Result<Value, EnvironmentError> {
    let env = &prepared.environment;
    Ok(json!({
        "digest":stored.digest, "environment_id":env.id, "task_count":prepared.task_inputs.len(),
        "request_digest":prepared.request_digest, "composed_commit_sha":stored.composed_commit_sha,
        "tree_sha":stored.composition_tree_sha, "artifact_digest":stored.artifact_digest,
        "provider":stored.composition_provider,
        "manifest_sha256":json_digest(stored.manifest.clone())?,
        "destination_sha256":destination_sha256(env, &prepared.project_slug)?,
    }))
}

pub(super) fn destination_sha256(
    env: &EnvironmentRecord,
    project_slug: &str,
) -> Result<String, EnvironmentError> {
    let mut config = env.provider_config.clone();
    if config["provider"] == "fake"
        && let Some(map) = config.as_object_mut()
    {
        // A simulated response is not a change of destination.
        map.remove("fake_outcome");
        map.remove("fake_candidate_outcome");
    }
    json_digest(json!({
        "project":project_slug,"environment":env.slug,
        "branch":env.target_branch,"tag":env.target_tag,"provider_config":config
    }))
}

#[derive(sqlx::FromRow)]
struct Creation {
    target_id: Uuid,
    actor_account_id: Option<Uuid>,
    metadata: Value,
    changed: bool,
}

// Before destination fingerprints, the only independent evidence of a change
// of destination is the environment's configuration audit after the freeze.
async fn creations(
    tx: &mut Transaction<'_, Postgres>,
    project: Uuid,
    id: Option<Uuid>,
) -> Result<Vec<Creation>, EnvironmentError> {
    Ok(sqlx::query_as(
        "SELECT a.target_id, a.actor_account_id, a.metadata,
                CASE WHEN a.metadata ? 'destination_sha256' THEN false ELSE EXISTS (
                    SELECT FROM audit_events u WHERE u.project_id=a.project_id
                    AND u.action='environment.updated' AND u.target_type='environment'
                    AND u.target_id::text=a.metadata->>'environment_id' AND u.seq>a.seq
                    AND u.metadata->'changed_fields' ?| ARRAY['provider_config','target_branch','target_tag','kind']
                ) END AS changed
         FROM audit_events a WHERE a.project_id=$1 AND a.action='environment.candidate_created'
         AND a.target_type='environment_candidate' AND a.outcome='success' AND a.actor_type='user'
         AND ($2::uuid IS NULL OR a.target_id=$2)"
    ).bind(project).bind(id).fetch_all(tx.as_mut()).await?)
}

async fn creation(
    tx: &mut Transaction<'_, Postgres>,
    stored: &CandidateRecord,
) -> Result<Creation, EnvironmentError> {
    let mut rows = creations(tx, stored.project_id, Some(stored.id)).await?;
    if rows.len() != 1 {
        return Err(invalid());
    }
    rows.pop().ok_or_else(invalid)
}

fn verify_inputs(
    prepared: &CandidatePreparation,
    stored: &CandidateRecord,
    audit: &Creation,
) -> Result<VerifiedCandidateIdentity, EnvironmentError> {
    let manifest = &stored.manifest;
    let proof = &manifest["verification"];
    let env = &prepared.environment;
    let provider = stored.composition_provider.as_deref().ok_or_else(invalid)?;
    if env.kind != CoreKind::Beta
        || stored.environment_id != Some(env.id)
        || stored.project_id != env.project_id
        || stored.name != prepared.composition.name
        || manifest["name"] != stored.name
        || stored.request_digest.as_deref() != Some(&prepared.request_digest)
        || normalized_provider_name(&env.provider_config).as_deref() != Some(provider)
        || proof["provider"] != provider
        || manifest["base_commit"] != prepared.composition.base_commit
    {
        return Err(invalid());
    }
    let frozen = validate_beta_candidate(&BetaCandidateInput {
        name: stored.name.clone(),
        tasks: prepared.task_inputs.clone(),
        tests_passed: proof["composition_verified"] == true && proof["verified"] == true,
        test_summary: manifest["test_summary"]
            .as_str()
            .ok_or_else(invalid)?
            .to_owned(),
        conflicts: Vec::new(),
    })
    .map_err(EnvironmentError::Rule)?;
    let tasks = manifest["tasks"].as_array().ok_or_else(invalid)?;
    let records = proof["tasks"].as_array().ok_or_else(invalid)?;
    if frozen.digest != stored.digest
        || manifest["digest"] != frozen.digest
        || frozen.name != stored.name
        || manifest["test_summary"] != frozen.test_summary
        || tasks.len() != frozen.tasks.len()
        || tasks.len() != records.len()
    {
        return Err(invalid());
    }
    let revisioned = proof.get("environment_revision").is_some();
    if revisioned
        && !proof["environment_revision"]
            .as_u64()
            .is_some_and(|v| (1..=env.revision).contains(&v))
    {
        return Err(invalid());
    }
    for ((task, record), entry) in tasks.iter().zip(records).zip(&frozen.tasks) {
        let input = prepared
            .composition_by_task
            .get(&entry.task_id)
            .ok_or_else(invalid)?;
        let evidence = prepared
            .evidence_by_task
            .get(&entry.task_id)
            .ok_or_else(invalid)?;
        if task["task_id"] != entry.task_id
            || task["merge_commit"] != entry.merge_commit
            || task["base_commit"] != input.base_commit
            || task["head_commit"] != input.head_commit
            || [
                "task_id",
                "run_id",
                "review_decision_id",
                "merge_commit",
                "verify_exit_code",
            ]
            .iter()
            .any(|key| record[*key] != evidence[*key])
            || record.get("task_revision").is_some() != revisioned
            || (revisioned
                && !record["task_revision"].as_u64().is_some_and(|v| {
                    (1..=evidence["task_revision"].as_u64().unwrap_or(0)).contains(&v)
                }))
        {
            return Err(EnvironmentError::Rule(
                EnvironmentRuleError::CandidateTaskUnverified,
            ));
        }
    }
    let identity = verify_frozen_candidate(stored, &prepared.composition)?;
    let mut expected = creation_metadata(stored, prepared)?;
    if !revisioned && let Some(fields) = expected.as_object_mut() {
        fields.remove("manifest_sha256");
        fields.remove("destination_sha256");
    }
    if audit.target_id != stored.id
        || stored.created_by.is_none()
        || audit.actor_account_id != stored.created_by
        || audit.changed
        || audit.metadata != expected
    {
        return Err(invalid());
    }
    Ok(identity)
}

/// Read-only pages see a single database snapshot. They never acquire the
/// exclusive task locks needed for actual deployment or obstruct a writer.
pub(super) async fn read_snapshot(
    pool: &PgPool,
) -> Result<Transaction<'static, Postgres>, EnvironmentError> {
    let mut tx = pool.begin().await?;
    sqlx::query("SET TRANSACTION ISOLATION LEVEL REPEATABLE READ, READ ONLY")
        .execute(tx.as_mut())
        .await?;
    Ok(tx)
}

/// One per read-only transaction. Environment lists, rollback history and
/// task badges can all refer to several builds from the same project.
pub(super) struct Projection {
    project: Uuid,
    inputs: OnceCell<ReadInputs>,
}

pub(super) struct ReadInputs {
    slug: String,
    pub history: History,
    evidence: Evidence,
}

impl Projection {
    pub fn new(project: Uuid) -> Self {
        Self {
            project,
            inputs: OnceCell::new(),
        }
    }

    pub async fn inputs(
        &self,
        tx: &mut Transaction<'_, Postgres>,
    ) -> Result<&ReadInputs, EnvironmentError> {
        self.inputs
            .get_or_try_init(|| async {
                let slug = sqlx::query_scalar(
                    "SELECT slug FROM projects WHERE id=$1 AND deleted_at IS NULL",
                )
                .bind(self.project)
                .fetch_optional(tx.as_mut())
                .await?
                .ok_or(EnvironmentError::NotFound)?;
                let history = History::load(tx, self.project).await?;
                let evidence = read_evidence(tx, self.project, &history).await?;
                Ok(ReadInputs {
                    slug,
                    history,
                    evidence,
                })
            })
            .await
    }
}

/// One candidate in a repeatable-read projection (for example the most
/// recently confirmed beta). The mutation path instead locks the inputs.
pub(super) async fn read_candidate(
    tx: &mut Transaction<'_, Postgres>,
    projection: &Projection,
    environment: &EnvironmentRecord,
    id: Uuid,
) -> Result<CandidateRecord, EnvironmentError> {
    let project = environment.project_id;
    if project != projection.project {
        return Err(EnvironmentError::NotFound);
    }
    let sql = format!(
        "SELECT {CANDIDATE_COLUMNS} FROM environment_candidates WHERE project_id=$1 AND id=$2"
    );
    let row = sqlx::query(sqlx::AssertSqlSafe(sql))
        .bind(project)
        .bind(id)
        .fetch_optional(tx.as_mut())
        .await?
        .ok_or_else(invalid)?;
    let stored = CandidateRecord::from_row(&row)?;
    let links: Vec<(Uuid, String)> = sqlx::query_as(
        "SELECT task_id,merge_commit FROM environment_candidate_tasks
         WHERE candidate_id=$1 ORDER BY task_id",
    )
    .bind(id)
    .fetch_all(tx.as_mut())
    .await?;
    let ids = check_links(&stored, &links)?;
    let inputs = projection.inputs(tx).await?;
    let prepared = prepare_candidate_sources(
        inputs.slug.clone(),
        environment.clone(),
        &stored.name,
        &ids,
        &inputs.evidence,
        &inputs.history,
    )?;
    verify_inputs(&prepared, &stored, &creation(tx, &stored).await?)?;
    Ok(stored)
}

/// Batch the evidence reads for a project. Invalid candidates remain visible
/// as history, but the client must not offer them for promotion.
pub(super) async fn list(
    tx: &mut Transaction<'_, Postgres>,
    project: Uuid,
) -> Result<Vec<EnvironmentCandidateView>, EnvironmentError> {
    let sql = format!(
        "SELECT {CANDIDATE_COLUMNS} FROM environment_candidates WHERE project_id=$1
        ORDER BY created_at DESC,id DESC"
    );
    let records = sqlx::query(sqlx::AssertSqlSafe(sql))
        .bind(project)
        .fetch_all(tx.as_mut())
        .await?
        .iter()
        .map(CandidateRecord::from_row)
        .collect::<Result<Vec<_>, _>>()?;
    if records.is_empty() {
        return Ok(Vec::new());
    }
    let projection = Projection::new(project);
    let sql = format!(
        "SELECT {ENV_COLUMNS} FROM environments WHERE project_id=$1 AND kind='beta' AND status='active'"
    );
    let environments = sqlx::query(sqlx::AssertSqlSafe(sql))
        .bind(project)
        .fetch_all(tx.as_mut())
        .await?
        .iter()
        .map(|row| EnvironmentRecord::from_row(row).map(|env| (env.id, env)))
        .collect::<Result<BTreeMap<_, _>, _>>()?;
    let mut audits = BTreeMap::new();
    for audit in creations(tx, project, None).await? {
        audits
            .entry(audit.target_id)
            .and_modify(|entry| *entry = None)
            .or_insert(Some(audit));
    }
    let rows: Vec<(Uuid, Uuid, String)> = sqlx::query_as(
        "SELECT l.candidate_id,l.task_id,l.merge_commit FROM environment_candidate_tasks l
         JOIN environment_candidates c ON c.id=l.candidate_id WHERE c.project_id=$1
         ORDER BY l.candidate_id,l.task_id",
    )
    .bind(project)
    .fetch_all(tx.as_mut())
    .await?;
    let mut links = BTreeMap::new();
    for (id, task, merge) in rows {
        links.entry(id).or_insert_with(Vec::new).push((task, merge));
    }
    let inputs = projection.inputs(tx).await?;
    let check = |stored: &CandidateRecord| -> Result<_, EnvironmentError> {
        let env = environments
            .get(&stored.environment_id.ok_or_else(invalid)?)
            .ok_or_else(invalid)?;
        let audit = audits
            .get(&stored.id)
            .and_then(Option::as_ref)
            .ok_or_else(invalid)?;
        let ids = check_links(stored, links.get(&stored.id).ok_or_else(invalid)?)?;
        let prepared = prepare_candidate_sources(
            inputs.slug.clone(),
            env.clone(),
            &stored.name,
            &ids,
            &inputs.evidence,
            &inputs.history,
        )?;
        verify_inputs(&prepared, stored, audit)
    };
    records
        .iter()
        .map(|record| {
            let mut view = record.to_view()?;
            view.manifest.verified = check(record).is_ok();
            Ok(view)
        })
        .collect()
}

async fn read_evidence(
    tx: &mut Transaction<'_, Postgres>,
    project: Uuid,
    history: &History,
) -> Result<Evidence, EnvironmentError> {
    let rows: Vec<(Uuid, String, i64)> = sqlx::query_as(
        "SELECT id,status,revision FROM tasks WHERE project_id=$1
         AND id=ANY($2) AND deleted_at IS NULL",
    )
    .bind(project)
    .bind(&history.order)
    .fetch_all(tx.as_mut())
    .await?;
    let mut tasks = BTreeMap::new();
    for (task, status, revision) in rows {
        tasks.insert(
            task,
            (
                status,
                u64::try_from(revision)
                    .map_err(|_| EnvironmentError::CorruptRow("task_revision"))?,
            ),
        );
    }
    let runs: Vec<_> = history.tasks.values().map(|entry| entry.run_id).collect();
    let decisions: Vec<(Uuid, Uuid, Uuid, String)> = sqlx::query_as(
        "SELECT DISTINCT ON (task_id,run_id) task_id,run_id,id,verdict FROM review_decisions
         WHERE run_id=ANY($1) ORDER BY task_id,run_id,created_at DESC,id DESC",
    )
    .bind(runs)
    .fetch_all(tx.as_mut())
    .await?;
    let reviews = decisions
        .into_iter()
        .map(|(task, run, id, result)| ((task, run), (id, result)))
        .collect();
    Ok(Evidence { tasks, reviews })
}

/// Check the exact original credential and the current project policy after
/// every potentially blocking write or read, including an idempotent reply.
pub(super) async fn commit(
    mut tx: Transaction<'_, Postgres>,
    state: &crate::AppState,
    credential: &MutationCredential<'_>,
    project: Uuid,
) -> Result<(), EnvironmentError> {
    credential
        .check(state, tx.as_mut(), project, Capability::EnvironmentDeploy)
        .await
        .map_err(EnvironmentError::Authorization)?;
    tx.commit().await?;
    Ok(())
}
