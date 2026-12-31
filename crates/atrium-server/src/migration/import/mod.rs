//! Owner-reviewed imports. No path, URL or command from a bundle is resolved.
mod db;
mod scan;
mod validate;

use crate::{
    AppState,
    api::{access::record_audit_in_tx, http::payload_too_large_error},
    artifacts::{
        service::PendingBlob,
        storage::{StagedUpload, content_sha256},
    },
    audit::AuditRecord,
    auth::{Principal, RateLimitPolicy, RequestContext},
    error::{ApiError, ApiResult, ErrorCode},
};
use atrium_contracts::migration::import::ImportReport;
use axum::{
    Json, Router,
    extract::{DefaultBodyLimit, FromRequest, Multipart, Request, State, multipart::Field},
    routing::post,
};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use validate::{Batch, rows, text};

const JSON: usize = 8 * 1024 * 1024;
const MEDIA: usize = 64 * 1024 * 1024;
const TOTAL: usize = 3 * JSON + MEDIA + 1024 * 1024;
static SLOTS: tokio::sync::Semaphore = tokio::sync::Semaphore::const_new(2);

pub(super) fn router() -> Router<AppState> {
    Router::new()
        .route("/api/v1/ops/imports", post(import))
        .layer(DefaultBodyLimit::max(TOTAL))
}

fn invalid() -> ApiError {
    ApiError::new(
        ErrorCode::ValidationFailed,
        "Invalid or unsupported legacy import bundle.",
    )
}
fn check(ok: bool) -> ApiResult<()> {
    if ok { Ok(()) } else { Err(invalid()) }
}

async fn field(m: &mut Multipart) -> ApiResult<Field<'_>> {
    m.next_field()
        .await
        .map_err(|_| invalid())?
        .ok_or_else(invalid)
}
async fn read(mut f: Field<'_>, name: &str, limit: usize) -> ApiResult<Vec<u8>> {
    check(f.name() == Some(name))?;
    let mut bytes = Vec::new();
    while let Some(chunk) = f.chunk().await.map_err(|_| invalid())? {
        if bytes.len() + chunk.len() > limit {
            return Err(payload_too_large_error(limit as u64));
        }
        bytes.extend_from_slice(&chunk);
    }
    Ok(bytes)
}
struct Upload {
    batch: Batch,
    report: ImportReport,
    files: BTreeMap<String, StagedUpload>,
    inspection: Value,
}

async fn receive(state: &AppState, request: Request) -> ApiResult<Upload> {
    let mut m = Multipart::from_request(request, state)
        .await
        .map_err(|_| invalid())?;
    let mode = read(field(&mut m).await?, "mode", 7).await?;
    let commit = mode == b"commit";
    check(commit || mode == b"dry_run")?;
    let next = field(&mut m).await?;
    let (review, plan) = if next.name() == Some("plan_sha256") {
        let reviewed = read(next, "plan_sha256", 71).await?;
        (
            Some(reviewed),
            read(field(&mut m).await?, "import-plan.json", JSON).await?,
        )
    } else {
        check(!commit)?;
        (None, read(next, "import-plan.json", JSON).await?)
    };
    let hash = content_sha256(&plan);
    check(review.as_deref().is_none_or(|v| v == hash.as_bytes()))?;
    let payload = read(field(&mut m).await?, "import-payload.json", JSON).await?;
    let manifest = read(field(&mut m).await?, "artifact-manifest.json", JSON).await?;
    let batch = tokio::task::spawn_blocking(move || validate::parse(&plan, &payload, &manifest))
        .await
        .map_err(|_| ApiError::internal_error())??;
    let mut files = BTreeMap::new();
    let mut inspection = json!({});
    while let Some(f) = m.next_field().await.map_err(|_| invalid())? {
        let name = f
            .name()
            .filter(|n| n.len() == 69)
            .ok_or_else(invalid)?
            .to_owned();
        let key = format!("sha256:{}", name.strip_prefix("blob-").ok_or_else(invalid)?);
        let (size, mime) = batch.blobs.get(&key).ok_or_else(invalid)?;
        check(inspection.get(&key).is_none())?;
        let bytes = read(f, &name, *size).await?;
        check(bytes.len() == *size)?;
        let mime = mime.clone();
        let store = state.artifact_store().clone();
        let expected = key.clone();
        let (info, file) = tokio::task::spawn_blocking(move || -> ApiResult<_> {
            check(content_sha256(&bytes) == expected)?;
            let info = scan::inspect(store.config(), &bytes, &mime)?;
            let file = if commit {
                let mut file = store
                    .stage_upload()
                    .map_err(|_| ApiError::internal_error())?;
                file.append(&bytes)
                    .map_err(|_| ApiError::internal_error())?;
                file.finish().map_err(|_| ApiError::internal_error())?;
                check(file.content_hash() == expected)?;
                Some(file)
            } else {
                None
            };
            Ok((info, file))
        })
        .await
        .map_err(|_| ApiError::internal_error())??;
        inspection[&key] = info;
        if let Some(file) = file {
            files.insert(key, file);
        }
    }
    check(
        inspection
            .as_object()
            .is_some_and(|o| o.len() == batch.blobs.len()),
    )?;
    let report = ImportReport {
        mode: if commit { "commit" } else { "dry_run" }.into(),
        plan_sha256: hash,
        source_system: text(&batch.payload, "source_system")?.into(),
        counts: batch.plan["counts"]["import"].clone(),
        replayed: false,
        identities: rows(&batch.plan, "id_map")?.len(),
        notices: vec![
            "Counts describe verified input. Projects are archived. Repository URLs and commands are discarded.".into(),
            "No logins created. Only explicitly mapped memberships are applied.".into(),
            "Review tasks become backlog. Runs, events, design, costs, budgets, attempts, role and execution settings are historical only.".into(),
            "Knowledge is proposed. Stable keys, tags, pins and run citations are historical only.".into(),
            "Intake rounds retain source viewports and use inspected dimensions where available. No proof, trace indexing or automation.".into()
        ],
    };
    Ok(Upload {
        batch,
        report,
        files,
        inspection,
    })
}

async fn import(
    State(state): State<AppState>,
    principal: Principal,
    context: RequestContext,
    request: Request,
) -> ApiResult<Json<ImportReport>> {
    let (actor, credential) = super::authorize(
        &state,
        &principal,
        &context,
        request.headers(),
        "ops.legacy_import",
    )
    .await?;
    if request.uri().query().is_some() {
        return Err(ApiError::malformed_request());
    }
    let limiter = state.auth().rate_limiter();
    let key = format!("ops.import:{}", actor.account_id);
    let policy = RateLimitPolicy::new(30, time::Duration::minutes(1));
    let now = state.auth().now();
    let capacity_error = || ApiError::new(ErrorCode::RateLimited, "Import capacity exceeded.");
    limiter
        .check(&key, policy, now)
        .map_err(|e| capacity_error().with_retry_after_ms(e.retry_after_ms()))?;
    limiter.record_failure(&key, policy, now);
    let _slot = SLOTS.try_acquire().map_err(|_| capacity_error())?;
    let Upload {
        batch,
        mut report,
        files,
        inspection,
    } = tokio::time::timeout(
        std::time::Duration::from_secs(180),
        receive(&state, request),
    )
    .await
    .map_err(|_| invalid())??;
    let mut tx = state.pool().begin().await.map_err(db::db_error)?;
    let hash = &report.plan_sha256;
    report.replayed = db::preflight(&mut tx, &state, &batch, hash).await?;
    if report.mode == "dry_run" {
        credential.check_global(&state, tx.as_mut()).await?;
        tx.rollback().await.map_err(db::db_error)?;
        return Ok(Json(report));
    }
    let mut pending = Vec::new();
    if !report.replayed {
        for file in files.into_values() {
            pending.push(PendingBlob::lock(&mut tx, file).await?);
        }
        let retention = state
            .artifact_store()
            .config()
            .default_retention()
            .map(|d| {
                state
                    .auth()
                    .now()
                    .checked_add(d)
                    .ok_or_else(ApiError::internal_error)
            })
            .transpose()?;
        db::insert(
            &mut tx,
            &batch,
            actor.account_id,
            hash,
            &inspection,
            retention,
        )
        .await?;
    }
    let audit =
        AuditRecord::custom(actor.audit_actor(), "ops.legacy_import").with_metadata(json!({
            "source_system": report.source_system,
            "plan_sha256": hash,
            "counts": report.counts,
            "replayed": report.replayed
        }));
    record_audit_in_tx(&mut tx, &context, audit).await?;
    credential.check_global(&state, tx.as_mut()).await?;
    let published = PendingBlob::publish_all(state.artifact_store(), pending)?;
    if !report.replayed {
        db::verify_store(&state, &batch)?;
    }
    credential.check_global(&state, tx.as_mut()).await?;
    published.before_commit();
    tx.commit().await.map_err(db::db_error)?;
    Ok(Json(report))
}
