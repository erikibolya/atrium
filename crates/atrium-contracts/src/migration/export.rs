//! Portable project export wire format.
use std::collections::BTreeMap;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// Snapshot returned by the project export endpoint. Blobs are fetched separately.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ProjectExport {
    /// Inventory used to verify both the data and the downloads.
    pub manifest: ExportManifest,
    /// UTF-8 JSON Lines, including the final LF for each record.
    pub files: BTreeMap<String, String>,
}

/// Portable manifest, written alongside the JSONL files.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ExportManifest {
    /// Format version, currently 1.
    pub schema_version: u32,
    /// Producing server version.
    pub atrium_version: String,
    /// Project to which all records belong.
    pub project_id: Uuid,
    /// Display name after secret filtering.
    pub project_name: String,
    /// UTC snapshot time in RFC 3339.
    pub generated_at: String,
    /// Each JSONL basename without extension, plus "artifacts" for binary entries.
    pub counts: BTreeMap<String, u64>,
    /// One descriptor per JSONL file, including empty collections.
    pub files: Vec<ExportFile>,
    /// Separately downloadable original media.
    pub artifacts: Vec<ExportArtifact>,
    /// Scope, redaction and omission notices for the operator.
    pub exclusions: Vec<String>,
}

/// Integrity descriptor for one data file.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ExportFile {
    /// Single lowercase basename, including extension.
    pub path: String,
    /// `sha256:` followed by 64 lowercase hex characters.
    pub sha256: String,
    /// Exact UTF-8 byte length.
    pub size_bytes: u64,
}

/// Integrity descriptor for one binary download.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ExportArtifact {
    /// Project-local download identifier.
    pub artifact_id: Uuid,
    /// `sha256:` followed by 64 lowercase hex characters.
    pub sha256: String,
    /// Exact binary length.
    pub size_bytes: u64,
    /// Verified media type.
    pub mime: String,
    /// Original allowlisted artifact category.
    pub kind: String,
}
