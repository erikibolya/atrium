//! A complete rebuild can change the bytes. It cannot silently lose a
//! screenshot or exchange two assets merely because they share a role.

use super::{PreviewArtifactRef, PreviewArtifactRole, VariantPreviewContext};
use serde_json::{Value, json};
use std::collections::BTreeSet;

pub(super) fn compare(
    ctx: &VariantPreviewContext,
    originals: &[PreviewArtifactRef],
    current: &[Value],
) -> Option<(bool, Vec<Value>)> {
    let previous = ctx.metadata.get("artifacts").and_then(Value::as_array);
    let mut used_indices = BTreeSet::new();
    let mut matches = Vec::new();
    if !originals
        .iter()
        .any(|item| item.role == PreviewArtifactRole::Preview)
    {
        return None;
    }
    let mut equivalent = true;
    for original in originals {
        let role = original.role.as_str();
        let id = original.artifact_id.to_string();
        let paths = if original.role == PreviewArtifactRole::Asset {
            let paths: Vec<_> = previous?
                .iter()
                .filter(|item| item["role"] == role && item["artifact_id"] == id)
                .map(|item| item["path"].as_str())
                .collect();
            if paths.is_empty() || paths.contains(&None) {
                return None;
            }
            paths
        } else {
            vec![None]
        };
        for path in paths {
            let (index, item) = current.iter().enumerate().find(|(_, item)| {
                item["role"] == role && path.is_none_or(|path| item["path"] == path)
            })?;
            if !used_indices.insert(index) {
                return None;
            }
            let equal = original
                .sha256
                .as_ref()
                .is_some_and(|sha| item["sha256"] == sha.as_str())
                && original
                    .mime
                    .as_ref()
                    .is_some_and(|mime| item["mime"] == *mime)
                && original
                    .size_bytes
                    .is_some_and(|size| item["size_bytes"] == size);
            equivalent &= equal;
            matches.push(json!({
                "role":role, "path":item["path"],
                "original_artifact_id":id, "original_sha256":original.sha256,
                "rebuilt_artifact_id":item["artifact_id"], "rebuilt_sha256":item["sha256"],
                "equal":equal,
            }));
        }
    }
    Some((equivalent && used_indices.len() == current.len(), matches))
}
