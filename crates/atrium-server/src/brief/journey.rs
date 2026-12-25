//! Source identities live in each workspace snapshot. An image is a shared
//! content attachment and never owns a source name, position or preview.
use crate::api::http::{body_validation_failed, database_error};
use crate::error::{ApiError, ApiResult};
use atrium_contracts::validation::ValidationIssue;
use serde_json::{Map, Value};
use sqlx::{Postgres, Transaction};
use std::collections::{HashMap, HashSet};
use uuid::Uuid;

pub(super) enum Source<'a> {
    Create,
    Edit(&'a Value),
    Restore,
}

fn invalid_link() -> ApiError {
    body_validation_failed(vec![ValidationIssue::body(
        "/workspace/journey_original_ids",
        "invalid_reference",
        "The original must belong to this brief and match the journey image at this index.",
    )])
}

// Keep duplicates in the index so an ambiguous name cannot be mistaken for a rename.
fn positions(images: &[Value]) -> HashMap<&str, Option<usize>> {
    let mut result = HashMap::new();
    for (pos, image) in images.iter().enumerate() {
        if let Some(name) = image.as_str() {
            result
                .entry(name)
                .and_modify(|slot| *slot = None)
                .or_insert(Some(pos));
        }
    }
    result
}

/// Follow a retained name across reordering. A name replaced in place is a
/// rename only if neither name occurs elsewhere in the opposite version.
/// A lost and a new link to the same attachment in one edit would silently
/// transfer an original to an unrelated frame; reject that ambiguous edit.
fn source_bindings(
    previous: &Value,
    images: &[Value],
    current: &HashMap<&str, Option<usize>>,
    links: &Map<String, Value>,
) -> ApiResult<Map<String, Value>> {
    let old_images = previous["journey_images"]
        .as_array()
        .map_or(&[][..], Vec::as_slice);
    let mut bindings = Map::new();
    let mut lost = HashSet::new();
    let mut used = HashSet::new();
    if let Some(old_links) = previous["journey_original_ids"].as_object() {
        let old = positions(old_images);
        for (index, image) in old_links {
            let pos = index.parse::<usize>().map_err(|_| invalid_link())?;
            let key = old_images
                .get(pos)
                .and_then(Value::as_str)
                .ok_or_else(invalid_link)?;
            let destination = current.get(key).copied().unwrap_or_else(|| {
                images
                    .get(pos)
                    .and_then(Value::as_str)
                    .filter(|new| !old.contains_key(new))
                    .map(|_| pos)
            });
            let Some(target) = destination
                .map(|i| i.to_string())
                .filter(|i| links.get(i) == Some(image))
            else {
                lost.insert(image.as_str().ok_or_else(invalid_link)?);
                continue;
            };
            let binding = match previous["journey_original_bindings"].get(index) {
                Some(id) => Uuid::parse_str(id.as_str().ok_or_else(invalid_link)?)
                    .map_err(|_| invalid_link())?,
                None => Uuid::now_v7(), // A snapshot predating source UUIDs.
            };
            if !used.insert(binding)
                || bindings
                    .insert(target, Value::String(binding.to_string()))
                    .is_some()
            {
                return Err(invalid_link());
            }
        }
    }
    for (index, image) in links {
        if !bindings.contains_key(index) {
            if lost.contains(image.as_str().ok_or_else(invalid_link)?) {
                return Err(invalid_link());
            }
            bindings.insert(index.clone(), Value::String(Uuid::now_v7().to_string()));
        }
    }
    Ok(bindings)
}

pub(super) async fn validate_links(
    tx: &mut Transaction<'_, Postgres>,
    project: Uuid,
    brief: Uuid,
    workspace: &mut Value,
    source: Source<'_>,
) -> ApiResult<()> {
    let ws = workspace.as_object().ok_or_else(invalid_link)?;
    if ws.contains_key("_journey_preview_refs")
        || ws.get("journey_previews").is_some_and(|p| {
            p.as_array()
                .is_none_or(|items| items.iter().any(|v| !v.is_string()))
        })
    {
        return Err(body_validation_failed(vec![ValidationIssue::body(
            "/workspace/journey_previews",
            "invalid_format",
            "Expected an array of preview strings.",
        )]));
    }
    let links = ws
        .get("journey_original_ids")
        .map(|value| value.as_object().ok_or_else(invalid_link))
        .transpose()?;
    let Some(links) = links.filter(|map| !map.is_empty()) else {
        let ws = workspace.as_object_mut().ok_or_else(invalid_link)?;
        ws.remove("journey_original_sha256");
        ws.remove("journey_original_bindings");
        return Ok(());
    };
    let images = ws
        .get("journey_images")
        .and_then(Value::as_array)
        .ok_or_else(invalid_link)?;
    let previews = ws
        .get("journey_previews")
        .and_then(Value::as_array)
        .ok_or_else(invalid_link)?;
    // Import limits the number of distinct attachments. Each named source
    // may independently reference any one of those project-scoped rows.
    if images.len() != previews.len() || links.len() > images.len() {
        return Err(invalid_link());
    }
    // Only the locked head or an immutable historical snapshot supplies identity.
    // Never trust a client-supplied binding UUID or digest for offline verification.
    let previous = match source {
        Source::Create => &Value::Null,
        Source::Edit(head) => head,
        Source::Restore => &*workspace,
    };
    let current = positions(images);
    let bindings = source_bindings(previous, images, &current, links)?;
    let attachments: HashMap<Uuid, String> = sqlx::query_as::<_, (Uuid, String)>(
        "SELECT id, sha256 FROM brief_images WHERE project_id = $1 AND brief_id = $2 FOR SHARE",
    )
    .bind(project)
    .bind(brief)
    .fetch_all(tx.as_mut())
    .await
    .map_err(|e| database_error(&e))?
    .into_iter()
    .collect();
    let mut hashes = Map::new();
    for (index, id) in links {
        let pos = index.parse::<usize>().map_err(|_| invalid_link())?;
        let key = images
            .get(pos)
            .and_then(Value::as_str)
            .ok_or_else(invalid_link)?;
        let preview = previews[pos].as_str().ok_or_else(invalid_link)?;
        if index != &pos.to_string()
            || key.is_empty()
            || preview.is_empty()
            || current.get(key) != Some(&Some(pos))
        {
            return Err(invalid_link());
        }
        let raw_id = id.as_str().ok_or_else(invalid_link)?;
        let image = Uuid::parse_str(raw_id).map_err(|_| invalid_link())?;
        if image.to_string() != raw_id {
            return Err(invalid_link());
        }
        let hash = attachments.get(&image).ok_or_else(invalid_link)?;
        hashes.insert(index.clone(), Value::String(hash.clone()));
    }
    let ws = workspace.as_object_mut().ok_or_else(invalid_link)?;
    ws.insert("journey_original_bindings".into(), Value::Object(bindings));
    ws.insert("journey_original_sha256".into(), Value::Object(hashes));
    Ok(())
}
