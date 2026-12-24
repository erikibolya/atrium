//! Persisted Design study -> Atrium Brief origin links.
//!
//! Links are project-scoped and resolve against immutable Brief revision snapshots. Resolution
//! never leaks cross-project content and reports revision changes, removed nodes and missing or
//! archived targets explicitly so clients can offer a safe return to project content.

use atrium_contracts::brief::{BriefGraphView, BriefSketchView};
use atrium_contracts::common::Metadata;
use atrium_contracts::design::DesignRoundId;
use atrium_contracts::design_brief_link::{DesignBriefLinkTargetState, DesignStudyBriefLinkView};
use atrium_contracts::ids::{DesignStudyId, DesignVariantId, ProjectId};
use atrium_core::design::{
    BriefLinkResolutionInput, resolve_brief_link as resolve_brief_link_rule,
};
use serde_json::Value;
use sqlx::postgres::PgRow;
use sqlx::types::Json;
use sqlx::{PgConnection, Postgres, Row, Transaction};
use time::OffsetDateTime;
use uuid::Uuid;

use crate::api::http::database_error;
use crate::error::{ApiError, ApiResult};

/// Immutable Brief revision snapshot used when creating a linked study.
pub(crate) struct BriefRevisionSnapshot {
    pub title: String,
    pub sketches: Vec<BriefSketchView>,
    targets: BriefTargets,
}

/// The screen determines the ID namespace. Workspace imports may have no graph nodes.
#[derive(serde::Deserialize)]
struct BriefTargets {
    graph: BriefGraphView,
    workspace_nodes: Value,
    #[serde(default)]
    images: Value,
    #[serde(default)]
    bindings: Value,
    #[serde(default)]
    previews: Value,
}

pub(crate) struct SourceNode<'a> {
    pub title: &'a str,
    pub text: &'a str,
    pub criteria: &'a [String],
    pub screen_title: Option<&'a str>,
}

impl BriefTargets {
    fn frame_source(&self, id: &str) -> Option<&Value> {
        let nodes = self.workspace_nodes.as_array()?;
        let find = |key: &str| nodes.iter().find(|n| n["id"].as_str() == Some(key));
        let node = find(id)?;
        // Same precedence as BriefJourneys: reference, action parent, node itself.
        Some(
            node["reference"]
                .as_str()
                .and_then(find)
                .or_else(|| {
                    if node["kind"] != "action" {
                        return None;
                    }
                    find(node["parent_id"].as_str()?).filter(|parent| parent["kind"] == "screen")
                })
                .unwrap_or(node),
        )
    }

    // A binding identifies one named source even if the underlying attachment
    // is shared. Older snapshots can only prove an unchanged source or frame.
    fn same_frame(&self, frame: &Value, head: &Self, candidate: &Value) -> bool {
        let index = |f: &Value| f["image"].as_u64().and_then(|i| usize::try_from(i).ok());
        let (Some(a), Some(b)) = (index(frame), index(candidate)) else {
            return false;
        };
        if let Some(binding) = self.bindings[a.to_string()].as_str() {
            return head.bindings[b.to_string()].as_str() == Some(binding);
        }
        if self.previews[a] != head.previews[b] {
            return false;
        }
        if let Some(name) = self.images[a].as_str() {
            return !name.is_empty()
                && head.images[b].as_str() == Some(name)
                && frame["label"] == candidate["label"];
        }
        head.images[b].is_null() && frame == candidate
    }

    fn current_screen(&self, head: &Self, screen: &str, id: &str) -> Option<String> {
        let Some(raw) = screen.strip_prefix("journeys:") else {
            return head.node(screen, id).map(|_| screen.to_owned());
        };
        let source = self.frame_source(id)?;
        let current = head.frame_source(id)?;
        if source["id"] != current["id"] {
            return None;
        }
        let frames = source["frames"].as_array()?;
        let pinned = frames.get(raw.parse::<usize>().ok()?)?;
        // Reject ambiguous aliases in either revision rather than picking the
        // first frame using the same original.
        if frames
            .iter()
            .filter(|f| self.same_frame(pinned, self, f))
            .count()
            != 1
        {
            return None;
        }
        let mut matches = current["frames"]
            .as_array()?
            .iter()
            .enumerate()
            .filter(|(_, f)| self.same_frame(pinned, head, f));
        let (index, _) = matches.next()?;
        matches
            .next()
            .is_none()
            .then(|| format!("journeys:{index}"))
    }

    fn node(&self, screen: &str, id: &str) -> Option<SourceNode<'_>> {
        if screen == "brief_editor" {
            let node = self.graph.nodes.iter().find(|node| node.id == id)?;
            return Some(SourceNode {
                title: &node.title,
                text: &node.text,
                criteria: &node.acceptance_criteria,
                screen_title: None,
            });
        }
        let nodes = self.workspace_nodes.as_array()?;
        let find = |key: &str| nodes.iter().find(|n| n["id"].as_str() == Some(key));
        let node = find(id)?;
        let frame = match screen {
            "catalog" | "steps" | "journeys" => None,
            _ => {
                let raw = screen.strip_prefix("journeys:")?;
                if !raw.bytes().all(|b| b.is_ascii_digit()) {
                    return None;
                }
                let index = raw.parse::<usize>().ok()?;
                let source = self.frame_source(id)?;
                Some(source["frames"].as_array()?.get(index)?.as_object()?)
            }
        };
        Some(SourceNode {
            title: node["title"].as_str()?,
            text: node["detail"]
                .as_str()
                .filter(|v| !v.trim().is_empty())
                .or_else(|| node["summary"].as_str())
                .unwrap_or_default(),
            criteria: &[],
            screen_title: frame.and_then(|f| f.get("label")).and_then(Value::as_str),
        })
    }
}

impl BriefRevisionSnapshot {
    pub(crate) fn node(&self, screen: &str, id: &str) -> Option<SourceNode<'_>> {
        let mut node = self.targets.node(screen, id)?;
        if screen == "brief_editor" {
            let source = self.targets.graph.nodes.iter().find(|n| n.id == id)?;
            node.screen_title = self.sketch_title(source.sketch_id.as_deref());
        }
        Some(node)
    }

    pub(crate) fn sketch_title(&self, sketch_id: Option<&str>) -> Option<&str> {
        let id = sketch_id?;
        self.sketches
            .iter()
            .find(|sketch| sketch.id == id)
            .map(|sketch| sketch.title.as_str())
    }
}

/// Loads a pinned Brief revision snapshot in the same project.
pub(crate) async fn load_brief_revision_snapshot(
    connection: &mut PgConnection,
    project_id: Uuid,
    brief_id: Uuid,
    revision: u64,
    screen: &str,
) -> ApiResult<Option<BriefRevisionSnapshot>> {
    let revision_i64 = i64::try_from(revision).map_err(|_| ApiError::internal_error())?;
    let row = sqlx::query(
        "SELECT title, sketches, jsonb_build_object('graph', graph, 'workspace_nodes',
             CASE WHEN $4 = 'steps' THEN workspace->'steps'
                  WHEN $4 <> 'brief_editor' THEN workspace->'spec_nodes' END) AS targets
         FROM brief_revisions
         WHERE brief_id = $1 AND project_id = $2 AND revision = $3",
    )
    .bind(brief_id)
    .bind(project_id)
    .bind(revision_i64)
    .bind(screen)
    .fetch_optional(connection)
    .await
    .map_err(|error| database_error(&error))?;
    let Some(row) = row else {
        return Ok(None);
    };
    Ok(Some(snapshot_from_row(&row)?))
}

fn snapshot_from_row(row: &PgRow) -> ApiResult<BriefRevisionSnapshot> {
    let title: String = row
        .try_get("title")
        .map_err(|_| ApiError::internal_error())?;
    let targets: Json<BriefTargets> = row
        .try_get("targets")
        .map_err(|_| ApiError::internal_error())?;
    let sketches: Json<Vec<BriefSketchView>> = row
        .try_get("sketches")
        .map_err(|_| ApiError::internal_error())?;
    Ok(BriefRevisionSnapshot {
        title,
        targets: targets.0,
        sketches: sketches.0,
    })
}

/// Inserts the durable origin link for a newly created study.
#[allow(clippy::too_many_arguments)]
pub(crate) async fn insert_brief_link_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    study_id: Uuid,
    project_id: Uuid,
    brief_id: Uuid,
    brief_revision: u64,
    node_id: &str,
    screen: &str,
    state: &Metadata,
    created_by: Uuid,
    now: OffsetDateTime,
) -> ApiResult<()> {
    let revision_i64 = i64::try_from(brief_revision).map_err(|_| ApiError::internal_error())?;
    sqlx::query(
        "INSERT INTO design_study_brief_links \
         (study_id, project_id, brief_id, brief_revision, node_id, screen, state, created_by, \
          created_at, updated_at) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $9)",
    )
    .bind(study_id)
    .bind(project_id)
    .bind(brief_id)
    .bind(revision_i64)
    .bind(node_id)
    .bind(screen)
    .bind(Json(Value::Object(state.clone())))
    .bind(created_by)
    .bind(now)
    .execute(tx.as_mut())
    .await
    .map_err(|error| database_error(&error))?;
    Ok(())
}

/// Associates the human-approved/selected variant with the origin link.
pub(crate) async fn set_brief_link_variant_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    study_id: Uuid,
    variant_id: Uuid,
    now: OffsetDateTime,
) -> ApiResult<()> {
    sqlx::query(
        "UPDATE design_study_brief_links SET variant_id = $1, updated_at = $2 \
         WHERE study_id = $3 AND (variant_id IS NULL OR variant_id <> $1)",
    )
    .bind(variant_id)
    .bind(now)
    .bind(study_id)
    .execute(tx.as_mut())
    .await
    .map_err(|error| database_error(&error))?;
    Ok(())
}

/// Clears the variant association when a study revision supersedes the current selection.
pub(crate) async fn clear_brief_link_variant_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    study_id: Uuid,
    now: OffsetDateTime,
) -> ApiResult<()> {
    sqlx::query(
        "UPDATE design_study_brief_links SET variant_id = NULL, updated_at = $1 \
         WHERE study_id = $2 AND variant_id IS NOT NULL",
    )
    .bind(now)
    .bind(study_id)
    .execute(tx.as_mut())
    .await
    .map_err(|error| database_error(&error))?;
    Ok(())
}

struct LinkRow {
    study_id: Uuid,
    project_id: Uuid,
    brief_id: Uuid,
    brief_revision: u64,
    node_id: String,
    screen: String,
    state: Metadata,
    variant_id: Option<Uuid>,
}

fn parse_link_row(row: &PgRow) -> ApiResult<LinkRow> {
    let revision: i64 = row
        .try_get("brief_revision")
        .map_err(|_| ApiError::internal_error())?;
    let brief_revision = u64::try_from(revision).map_err(|_| ApiError::internal_error())?;
    let state_json: Json<Value> = row
        .try_get("state")
        .map_err(|_| ApiError::internal_error())?;
    let Value::Object(state) = state_json.0 else {
        return Err(ApiError::internal_error());
    };
    Ok(LinkRow {
        study_id: row
            .try_get("study_id")
            .map_err(|_| ApiError::internal_error())?,
        project_id: row
            .try_get("project_id")
            .map_err(|_| ApiError::internal_error())?,
        brief_id: row
            .try_get("brief_id")
            .map_err(|_| ApiError::internal_error())?,
        brief_revision,
        node_id: row
            .try_get("node_id")
            .map_err(|_| ApiError::internal_error())?,
        screen: row
            .try_get("screen")
            .map_err(|_| ApiError::internal_error())?,
        state,
        variant_id: row
            .try_get("variant_id")
            .map_err(|_| ApiError::internal_error())?,
    })
}

/// Resolves the persisted origin link for a study in the same project.
#[allow(clippy::too_many_lines)]
pub(crate) async fn resolve_study_brief_link(
    connection: &mut PgConnection,
    project_id: Uuid,
    study_id: Uuid,
) -> ApiResult<Option<DesignStudyBriefLinkView>> {
    // Read the head and the pinned snapshot together. Project just the relevant workspace
    // array, excluding embedded Journey previews and unrelated multi-megabyte sections.
    let row = sqlx::query(
        "SELECT l.study_id, l.project_id, l.brief_id, l.brief_revision, l.node_id, l.screen,
                l.state, v.id AS variant_id, v.round_id, h.title, h.revision,
                jsonb_build_object('graph', r.graph, 'workspace_nodes',
                    CASE WHEN l.screen = 'steps' THEN r.workspace->'steps'
                         WHEN l.screen <> 'brief_editor' THEN r.workspace->'spec_nodes' END,
                    'bindings', CASE WHEN l.screen LIKE 'journeys:%' THEN r.workspace->'journey_original_bindings' END,
                    'images', CASE WHEN l.screen LIKE 'journeys:%' THEN r.workspace->'journey_images' END,
                    'previews', CASE WHEN l.screen LIKE 'journeys:%' THEN r.workspace->'_journey_preview_refs' END) AS pinned,
                CASE WHEN h.id IS NOT NULL THEN jsonb_build_object('graph', h.graph, 'workspace_nodes',
                    CASE WHEN l.screen = 'steps' THEN h.workspace->'steps'
                         WHEN l.screen <> 'brief_editor' THEN h.workspace->'spec_nodes' END,
                    'bindings', CASE WHEN l.screen LIKE 'journeys:%' THEN h.workspace->'journey_original_bindings' END,
                    'images', CASE WHEN l.screen LIKE 'journeys:%' THEN h.workspace->'journey_images' END,
                    'previews', CASE WHEN l.screen LIKE 'journeys:%' THEN h.workspace->'_journey_preview_refs' END) END AS head
         FROM design_study_brief_links l
         JOIN design_studies s ON s.id = l.study_id AND s.project_id = l.project_id
         JOIN brief_revisions r ON r.brief_id = l.brief_id AND r.project_id = l.project_id
             AND r.revision = l.brief_revision
         LEFT JOIN brief_documents h ON h.id = l.brief_id AND h.project_id = l.project_id
             AND h.archived_at IS NULL
         LEFT JOIN design_variants v ON v.id = l.variant_id AND v.study_id = l.study_id
         WHERE l.study_id = $1 AND l.project_id = $2",
    )
    .bind(study_id)
    .bind(project_id)
    .fetch_optional(connection)
    .await
    .map_err(|error| database_error(&error))?;
    let Some(row) = row else {
        return Ok(None);
    };
    let link = parse_link_row(&row)?;
    let Json(pinned): Json<BriefTargets> = row
        .try_get("pinned")
        .map_err(|_| ApiError::internal_error())?;
    let head: Option<Json<BriefTargets>> = row
        .try_get("head")
        .map_err(|_| ApiError::internal_error())?;
    let head_revision = row
        .try_get::<Option<i64>, _>("revision")
        .map_err(|_| ApiError::internal_error())?
        .map(u64::try_from)
        .transpose()
        .map_err(|_| ApiError::internal_error())?;
    let round_id: Option<Uuid> = row
        .try_get("round_id")
        .map_err(|_| ApiError::internal_error())?;
    let origin = pinned.node(&link.screen, &link.node_id);
    let current_screen = head.as_ref().and_then(|h| {
        if head_revision == Some(link.brief_revision) {
            return origin.as_ref().map(|_| link.screen.clone());
        }
        pinned.current_screen(h, &link.screen, &link.node_id)
    });
    let resolution = resolve_brief_link_rule(BriefLinkResolutionInput {
        head_exists: head.is_some(),
        head_archived: false,
        head_revision,
        pinned_revision: link.brief_revision,
        pinned_node_exists: origin.is_some(),
        current_node_exists: current_screen.is_some(),
    });
    let node_title = origin
        .filter(|_| head.is_some())
        .map(|n| n.title.to_owned());
    Ok(Some(DesignStudyBriefLinkView {
        study_id: DesignStudyId::from_uuid(link.study_id),
        project_id: ProjectId::from_uuid(link.project_id),
        brief_id: link.brief_id.to_string(),
        brief_revision: link.brief_revision,
        node_id: link.node_id,
        screen: current_screen.unwrap_or(link.screen),
        state: link.state,
        variant_id: link.variant_id.map(DesignVariantId::from_uuid),
        current_brief_revision: head_revision,
        brief_title: row
            .try_get("title")
            .map_err(|_| ApiError::internal_error())?,
        round_id: round_id.map(DesignRoundId::from_uuid),
        node_title,
        revision_changed: resolution.revision_changed,
        node_present_at_revision: resolution.node_present_at_revision,
        node_present_current: resolution.node_present_current,
        broken: resolution.broken,
        target_available: resolution.target_available,
        target_state: DesignBriefLinkTargetState::from(resolution.target_state),
    }))
}

/// Loads the resolved origin link using a pool connection.
pub(crate) async fn get_brief_link(
    pool: &sqlx::PgPool,
    project_id: Uuid,
    study_id: Uuid,
) -> ApiResult<Option<DesignStudyBriefLinkView>> {
    let mut connection = pool
        .acquire()
        .await
        .map_err(|error| database_error(&error))?;
    resolve_study_brief_link(&mut connection, project_id, study_id).await
}
