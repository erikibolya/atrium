//! Recover the complete file list from the job that published a variant.
//! Variant metadata and the live artifact links are repairable copies.

use std::collections::BTreeSet;

use atrium_contracts::preview::PreviewArtifactRef;
use atrium_contracts::renderer::{RenderManifest, RenderVariantRequest, Viewport};
use serde_json::Value;
use sqlx::{PgConnection, Row};
use uuid::Uuid;

use crate::design::model::VariantRecord;
use crate::design::worker::render_artifact_kind_label;
use crate::queue::QueueError;

pub(crate) struct PublishedVariant {
    pub command: Uuid,
    pub worker: Uuid,
    pub preview: Uuid,
    pub screenshot: Option<Uuid>,
    pub files: Vec<Value>,
    /// One reference per role and storage object. `files` additionally keeps
    /// all paths (including aliases) for the comparison at publication.
    pub originals: Vec<PreviewArtifactRef>,
}

impl PublishedVariant {
    /// Validate every path, even when two assets have identical bytes and
    /// share a storage object. A partial set cannot become the next baseline.
    fn decode(row: &sqlx::postgres::PgRow) -> Option<Self> {
        let saved: Value = row.try_get("manifest").ok()?;
        // The worker receipt is redacted and may omit fields with defaults.
        // Compare typed manifests after applying the same redaction to the job.
        let receipt: RenderManifest = serde_json::from_value(row.try_get("receipt").ok()?).ok()?;
        let expected: RenderManifest =
            serde_json::from_value(atrium_core::redaction::redact_json_value(&saved)).ok()?;
        if receipt != expected {
            return None;
        }
        let manifest: RenderManifest = serde_json::from_value(saved).ok()?;
        let requested: Vec<RenderVariantRequest> =
            serde_json::from_value(row.try_get("variants").ok()?).ok()?;
        let key: &str = row.try_get("variant_key").ok()?;
        let view = manifest.variants.iter().find(|v| v.id == key)?;
        let plan = requested.iter().find(|v| v.id == key)?;
        let viewport: Viewport = serde_json::from_value(row.try_get("viewport").ok()?).ok()?;
        if view.name != row.try_get::<&str, _>("name").ok()?
            || view.viewport != viewport
            || plan.viewport != viewport
            || plan.theme != row.try_get::<Option<String>, _>("theme").ok()?
            || plan.route.as_ref().or(view.route.as_ref())
                != row.try_get::<Option<String>, _>("route").ok()?.as_ref()
            || manifest.adapter.version != row.try_get::<&str, _>("renderer_version").ok()?
        {
            return None;
        }
        let entries: Value = row.try_get("artifact_refs").ok()?;
        let mut files = Vec::new();
        let mut originals = Vec::new();
        let mut seen = BTreeSet::new();
        let mut paths = BTreeSet::new();
        let mut preview = None;
        let mut screenshot = None;
        for item in entries
            .as_array()?
            .iter()
            .filter(|item| item["variant_id"] == key)
        {
            let path = item["path"].as_str()?;
            let id = Uuid::parse_str(item["artifact_id"].as_str()?).ok()?;
            let entry = manifest.artifacts.iter().find(|a| a.path == path)?;
            let role = if path == view.preview_path {
                preview = Some(id);
                "preview"
            } else if Some(path) == view.screenshot_path.as_deref() {
                screenshot = Some(id);
                "screenshot"
            } else {
                "asset"
            };
            if !paths.insert(path)
                || !view.artifact_paths.iter().any(|p| p == path)
                || entry.variant_id.as_ref().is_some_and(|id| id != key)
                || item["role"] != role
                || item["sha256"] != entry.sha256.as_str()
                || item["mime"] != entry.mime
                || item["size_bytes"] != entry.size_bytes
                || item["kind"] != render_artifact_kind_label(entry.kind)
                || item["manifest_kind"] != render_artifact_kind_label(entry.kind)
            {
                return None;
            }
            if seen.insert((role, id)) {
                originals.push(serde_json::from_value(item.clone()).ok()?);
            }
            let mut file = item.clone();
            file.as_object_mut()?.remove("variant_id");
            files.push(file);
        }
        if paths.len() != view.artifact_paths.len()
            || screenshot.is_some() != view.screenshot_path.is_some()
        {
            return None;
        }
        Some(Self {
            command: row.try_get("command").ok()?,
            worker: row.try_get("worker").ok()?,
            preview: preview?,
            screenshot,
            files,
            originals,
        })
    }

    pub(crate) fn matches_originals(&self, refs: &[PreviewArtifactRef]) -> bool {
        refs.len() == self.originals.len() && self.originals.iter().all(|item| refs.contains(item))
    }

    pub(in crate::design) fn matches(&self, variant: &VariantRecord) -> bool {
        variant.preview_artifact_id == Some(self.preview)
            && variant.screenshot_artifact_id == self.screenshot
            && variant.manifest_artifact_id.is_none()
            && variant
                .metadata
                .get("artifacts")
                .and_then(Value::as_array)
                .is_some_and(|items| {
                    items.len() == self.files.len()
                        && self.files.iter().all(|file| items.contains(file))
                })
    }

    /// `render_job_id` retains the first render after a rebuild. Follow the
    /// current manifest back to its own completed command, including Designer.
    pub(crate) async fn load(
        conn: &mut PgConnection,
        project: Uuid,
        variant: Uuid,
        lock: bool,
    ) -> Result<Option<Self>, QueueError> {
        // PostgreSQL cannot lock the rows of a UNION. Lock the publishing job
        // and receipt in their own tables, and reject ambiguous publications.
        let suffix = if lock { " FOR SHARE OF v,j,c" } else { "" };
        let mut source = None;
        for (table, variants, kind) in [
            ("design_render_jobs", "j.variants", "design.render"),
            (
                "design_generation_jobs",
                "j.payload->'variants'",
                "design.generate",
            ),
        ] {
            let sql = format!(
                "SELECT c.id AS command,c.worker_id AS worker,v.manifest,v.variant_key,v.name,
                        v.viewport,v.theme,v.route,v.renderer_version,{variants} AS variants,j.artifact_refs,
                        c.result#>'{{result,manifest}}' AS receipt
                 FROM design_variants v JOIN {table} j ON j.study_id=v.study_id AND j.round_id=v.round_id
                   AND j.project_id=$1 AND j.state='succeeded'
                   AND j.request_id::text=v.manifest->>'request_id' AND j.result_manifest=v.manifest
                 JOIN worker_commands c ON c.id=j.command_id AND c.project_id=$1 AND c.kind=$3
                 WHERE v.id=$2 AND c.status='completed' AND c.worker_id IS NOT NULL
                   AND c.result->>'status'='succeeded' AND c.result->>'worker_id'=c.worker_id::text
                   AND c.result->>'lease_id'=c.lease_id::text LIMIT 2{suffix}"
            );
            let rows = sqlx::query(sqlx::AssertSqlSafe(sql))
                .bind(project)
                .bind(variant)
                .bind(kind)
                .fetch_all(&mut *conn)
                .await?;
            for row in rows {
                if source.replace(row).is_some() {
                    return Ok(None);
                }
            }
        }
        Ok(source.as_ref().and_then(Self::decode))
    }
}
