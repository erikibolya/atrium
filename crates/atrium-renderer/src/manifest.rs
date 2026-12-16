//! Manifest verification, output-tree validation and centralized output sanitization.
//!
//! The orchestrator calls [`verify_and_sanitize_outputs`] after an adapter emits its terminal
//! manifest. It verifies the manifest against the request and core rules, walks the output tree
//! without following symlinks, rejects undeclared/duplicate/escaped files, verifies declared hash
//! and byte size on actual bytes, enforces artifact/output caps, sanitizes HTML/CSS/SVG artifacts
//! in place, updates hashes/sizes/warnings/metadata and returns collected artifacts for upload.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io::Read as _;
use std::path::{Path, PathBuf};

use atrium_contracts::renderer::{
    RenderAction, RenderArtifact, RenderArtifactKind, RenderManifest, RenderRequest, RendererError,
    RendererErrorCode, RendererPreviewCsp, RendererSanitizationReport, RendererSanitizerPolicy,
};
use atrium_core::renderer::{
    ArtifactDigestExpectation, ManifestArtifactRule, ManifestRequestRules, ManifestRules,
    ManifestVariantRule, RequestVariantRule, ViewportRule, compute_artifact_digest,
    validate_manifest_rules, verify_artifact_bytes,
};

use crate::redact::DiagnosticsRedactor;
use crate::sanitize::{SanitizeError, sanitize_css, sanitize_html, sanitize_svg};

/// One verified (and possibly sanitized) artifact collected from the workspace output directory.
#[derive(Debug, Clone)]
pub struct CollectedArtifact {
    /// Manifest artifact entry updated to the sanitized bytes/hash/size.
    pub artifact: RenderArtifact,
    /// Absolute file path under the workspace output directory.
    pub file_path: PathBuf,
    /// Sanitization report when the artifact was HTML/CSS/SVG.
    pub sanitization: Option<RendererSanitizationReport>,
}

/// Result of manifest and output verification.
#[derive(Debug, Clone)]
pub struct ManifestVerification {
    /// Normalized manifest with sanitized hashes/sizes/warnings/metadata.
    pub manifest: RenderManifest,
    /// Collected artifacts sorted by manifest path.
    pub artifacts: Vec<CollectedArtifact>,
    /// Extra sanitizer warnings (prefixed with artifact path).
    pub warnings: Vec<String>,
    /// Sanitization reports for changed/warned artifacts.
    pub sanitization_reports: Vec<RendererSanitizationReport>,
}

fn protocol_error(message: &str) -> RendererError {
    RendererError::new(RendererErrorCode::ProtocolError, false, message)
}

fn manifest_invalid(message: &str, issues: Vec<String>) -> RendererError {
    let mut error = RendererError::new(RendererErrorCode::ManifestInvalid, false, message);
    if !issues.is_empty() {
        error.details.insert(
            "issues".to_owned(),
            serde_json::Value::Array(
                issues
                    .into_iter()
                    .take(50)
                    .map(serde_json::Value::String)
                    .collect(),
            ),
        );
    }
    error
}

fn hash_mismatch(message: &str) -> RendererError {
    RendererError::new(RendererErrorCode::HashMismatch, false, message)
}

fn artifact_io(message: &str) -> RendererError {
    RendererError::new(RendererErrorCode::ArtifactIoFailed, false, message)
}

fn manifest_to_rules(manifest: &RenderManifest) -> ManifestRules {
    ManifestRules {
        manifest_version: manifest.manifest_version,
        request_id: manifest.request_id.to_string(),
        adapter_name: adapter_name(manifest.adapter.name),
        adapter_version: manifest.adapter.version.clone(),
        adapter_protocol_version: manifest.adapter.protocol_version,
        source_commit: manifest.source_commit.clone(),
        variants: manifest
            .variants
            .iter()
            .map(|variant| ManifestVariantRule {
                id: variant.id.clone(),
                name: variant.name.clone(),
                viewport: ViewportRule {
                    width: variant.viewport.width,
                    height: variant.viewport.height,
                    device_scale_factor: variant.viewport.device_scale_factor,
                },
                route: variant.route.clone(),
                preview_path: variant.preview_path.clone(),
                screenshot_path: variant.screenshot_path.clone(),
                artifact_paths: variant.artifact_paths.clone(),
            })
            .collect(),
        artifacts: manifest
            .artifacts
            .iter()
            .map(|artifact| ManifestArtifactRule {
                path: artifact.path.clone(),
                kind: artifact_kind_name(artifact.kind).to_owned(),
                mime: artifact.mime.clone(),
                sha256: artifact.sha256.as_str().to_owned(),
                size_bytes: artifact.size_bytes,
                variant_id: artifact.variant_id.clone(),
            })
            .collect(),
    }
}

fn adapter_name(adapter: atrium_contracts::renderer::RendererAdapter) -> String {
    match adapter {
        atrium_contracts::renderer::RendererAdapter::StaticHtml => "static-html".to_owned(),
        atrium_contracts::renderer::RendererAdapter::PlaywrightWeb => "playwright-web".to_owned(),
        atrium_contracts::renderer::RendererAdapter::BlazorStatic => "blazor-static".to_owned(),
    }
}

fn artifact_kind_name(kind: RenderArtifactKind) -> &'static str {
    match kind {
        RenderArtifactKind::Screenshot => "screenshot",
        RenderArtifactKind::PreviewHtml => "preview_html",
        RenderArtifactKind::Pdf => "pdf",
        RenderArtifactKind::Css => "css",
        RenderArtifactKind::Asset => "asset",
        RenderArtifactKind::Log => "log",
        RenderArtifactKind::Metadata => "metadata",
    }
}

/// Verifies a normalized manifest and the actual output tree, sanitizes HTML/CSS/SVG preview
/// artifacts, and returns collected artifacts ready for upload.
///
/// # Errors
///
/// Returns typed infrastructure [`RendererError`] values (`manifest_invalid`, `hash_mismatch`,
/// `artifact_io_failed`, `protocol_error`) with fixed messages and no host paths.
#[allow(clippy::too_many_lines)]
pub fn verify_and_sanitize_outputs(
    output_dir: &Path,
    request: &RenderRequest,
    manifest: &RenderManifest,
    policy: &RendererSanitizerPolicy,
    redactor: &DiagnosticsRedactor,
) -> Result<ManifestVerification, RendererError> {
    if let Err(issues) = manifest.validate_against(request) {
        return Err(manifest_invalid(
            "Render manifest failed protocol validation.",
            issues
                .iter()
                .map(|issue| format!("{}: {}", issue.path, issue.code))
                .collect(),
        ));
    }
    let request_variants = request
        .variants
        .iter()
        .map(|variant| RequestVariantRule {
            id: variant.id.clone(),
            name: variant.name.clone(),
            viewport: ViewportRule {
                width: variant.viewport.width,
                height: variant.viewport.height,
                device_scale_factor: variant.viewport.device_scale_factor,
            },
            route: variant.route.clone(),
        })
        .collect::<Vec<_>>();
    let core_limits = crate::limits::to_core_limits(&request.limits);
    let rules = manifest_to_rules(manifest);
    let request_rules = ManifestRequestRules {
        request_id: &request.request_id.to_string(),
        adapter_name: &adapter_name(request.adapter),
        source_commit: &request.project.source_commit,
        validate_action: request.action == RenderAction::Validate,
        variants: &request_variants,
        limits: &core_limits,
    };
    if let Err(error) = validate_manifest_rules(&rules, &request_rules) {
        let issues = match error {
            atrium_core::renderer::RendererRuleError::ManifestInvalid { violations } => violations
                .into_iter()
                .map(|violation| format!("{}: {}", violation.path, violation.code))
                .collect(),
            _ => Vec::new(),
        };
        return Err(manifest_invalid(
            "Render manifest failed core validation.",
            issues,
        ));
    }

    if request.action == RenderAction::Validate {
        let entries =
            fs::read_dir(output_dir).map_err(|_| artifact_io("Output directory is unreadable."))?;
        if entries.into_iter().next().is_some() {
            return Err(protocol_error(
                "Validate action must not write output files.",
            ));
        }
        let mut sanitized_manifest = manifest.clone();
        sanitize_manifest_text(&mut sanitized_manifest, redactor, &[]);
        return Ok(ManifestVerification {
            manifest: sanitized_manifest,
            artifacts: Vec::new(),
            warnings: Vec::new(),
            sanitization_reports: Vec::new(),
        });
    }

    let canonical_output = fs::canonicalize(output_dir)
        .map_err(|_| artifact_io("Output directory is unavailable."))?;
    if !canonical_output.is_dir() {
        return Err(artifact_io("Output directory is unavailable."));
    }
    let files = scan_output_tree(&canonical_output, request)?;
    let declared_paths: BTreeSet<&str> = manifest
        .artifacts
        .iter()
        .map(|artifact| artifact.path.as_str())
        .collect();
    let mut undeclared = files
        .keys()
        .filter(|path| !declared_paths.contains(path.as_str()))
        .cloned()
        .collect::<Vec<_>>();
    if !undeclared.is_empty() {
        undeclared.sort();
        return Err(manifest_invalid(
            "Output directory contains undeclared files.",
            undeclared.into_iter().take(20).collect(),
        ));
    }
    for artifact in &manifest.artifacts {
        if !files.contains_key(&artifact.path) {
            return Err(artifact_io(
                "A declared artifact is missing from the output directory.",
            ));
        }
    }

    let mut collected = Vec::with_capacity(manifest.artifacts.len());
    let mut reports = Vec::new();
    let mut extra_warnings: Vec<String> = Vec::new();
    let mut updated_artifacts: BTreeMap<String, RenderArtifact> = BTreeMap::new();
    let total_limit = request.limits.max_total_artifact_bytes;
    let mut total_bytes: u64 = 0;
    let mut ordered = manifest.artifacts.clone();
    ordered.sort_by(|left, right| left.path.cmp(&right.path));
    for artifact in ordered {
        let file_path = files.get(&artifact.path).cloned().ok_or_else(|| {
            artifact_io("A declared artifact is missing from the output directory.")
        })?;
        let bytes = read_bounded_file(&file_path, request.limits.max_artifact_bytes)?;
        let actual_size = u64::try_from(bytes.len()).unwrap_or(u64::MAX);
        if actual_size > request.limits.max_artifact_bytes {
            return Err(manifest_invalid(
                "Artifact exceeds max_artifact_bytes.",
                vec![artifact.path.clone()],
            ));
        }
        if let Err(error) = verify_artifact_bytes(
            &bytes,
            &ArtifactDigestExpectation {
                sha256: artifact.sha256.as_str(),
                size_bytes: artifact.size_bytes,
            },
        ) {
            let _ = error;
            return Err(hash_mismatch(
                "Artifact bytes do not match the manifest hash/size.",
            ));
        }

        let (final_bytes, report) =
            maybe_sanitize_artifact(&artifact, bytes, policy, request, &file_path)?;
        let digest = compute_artifact_digest(&final_bytes);
        total_bytes = total_bytes.saturating_add(digest.size_bytes);
        if total_bytes > total_limit {
            return Err(manifest_invalid(
                "Total artifact bytes exceed max_total_artifact_bytes.",
                Vec::new(),
            ));
        }
        let mut updated = artifact.clone();
        updated.sha256 = atrium_contracts::ids::Sha256Hash::parse(&digest.sha256)
            .map_err(|_| hash_mismatch("Artifact hash formatting failed."))?;
        updated.size_bytes = digest.size_bytes;
        if let Some(report) = &report {
            for warning in &report.warnings {
                let message = format!("{}: {warning}", updated.path);
                if !extra_warnings.contains(&message) && extra_warnings.len() < 100 {
                    extra_warnings.push(message);
                }
            }
            if report.changed || !report.warnings.is_empty() {
                reports.push(report.clone());
            }
        }
        updated_artifacts.insert(updated.path.clone(), updated.clone());
        collected.push(CollectedArtifact {
            artifact: updated,
            file_path,
            sanitization: report,
        });
    }

    let mut sanitized_manifest = manifest.clone();
    sanitized_manifest.artifacts = manifest
        .artifacts
        .iter()
        .filter_map(|artifact| updated_artifacts.get(&artifact.path).cloned())
        .collect();
    add_sanitization_metadata(&mut sanitized_manifest, &reports, &extra_warnings);
    sanitize_manifest_text(&mut sanitized_manifest, redactor, &extra_warnings);
    Ok(ManifestVerification {
        manifest: sanitized_manifest,
        artifacts: collected,
        warnings: extra_warnings,
        sanitization_reports: reports,
    })
}

fn scan_output_tree(
    root: &Path,
    request: &RenderRequest,
) -> Result<BTreeMap<String, PathBuf>, RendererError> {
    let mut files = BTreeMap::new();
    let mut stack = vec![(root.to_path_buf(), String::new())];
    let max_scanned = usize::try_from(request.limits.max_artifacts)
        .unwrap_or(usize::MAX)
        .saturating_add(64)
        .min(10_000);
    while let Some((dir, prefix)) = stack.pop() {
        let entries =
            fs::read_dir(&dir).map_err(|_| artifact_io("Output directory is unreadable."))?;
        for entry in entries {
            let entry = entry.map_err(|_| artifact_io("Output directory is unreadable."))?;
            let file_name = entry.file_name();
            let Some(name) = file_name.to_str() else {
                return Err(manifest_invalid(
                    "Output contains a non-UTF-8 file name.",
                    Vec::new(),
                ));
            };
            if name.is_empty() || name == "." || name == ".." {
                return Err(manifest_invalid(
                    "Output contains an unsafe file name.",
                    Vec::new(),
                ));
            }
            let relative = if prefix.is_empty() {
                name.to_owned()
            } else {
                format!("{prefix}/{name}")
            };
            if atrium_core::renderer::validate_relative_posix_path(&relative, false).is_err() {
                return Err(manifest_invalid(
                    "Output contains an unsafe relative path.",
                    vec![relative],
                ));
            }
            let path = entry.path();
            let metadata = fs::symlink_metadata(&path)
                .map_err(|_| artifact_io("Output entry is unreadable."))?;
            if metadata.file_type().is_symlink() {
                return Err(manifest_invalid(
                    "Output contains symlink entries.",
                    vec![relative],
                ));
            }
            #[cfg(unix)]
            {
                use std::os::unix::fs::MetadataExt as _;
                if metadata.is_file() && metadata.nlink() > 1 {
                    return Err(manifest_invalid(
                        "Output contains hard-linked files.",
                        vec![relative],
                    ));
                }
            }
            if metadata.is_dir() {
                stack.push((path, relative));
            } else if metadata.is_file() {
                let canonical = fs::canonicalize(&path)
                    .map_err(|_| artifact_io("Output entry is unreadable."))?;
                if !canonical.starts_with(root) {
                    return Err(manifest_invalid(
                        "Output entry escapes the output directory.",
                        vec![relative],
                    ));
                }
                if files.len() >= max_scanned {
                    return Err(manifest_invalid(
                        "Output directory contains too many files.",
                        Vec::new(),
                    ));
                }
                if files.insert(relative.clone(), canonical).is_some() {
                    return Err(manifest_invalid(
                        "Output contains duplicate paths.",
                        vec![relative],
                    ));
                }
            } else {
                return Err(manifest_invalid(
                    "Output contains a non-regular file.",
                    vec![relative],
                ));
            }
        }
    }
    Ok(files)
}

fn read_bounded_file(path: &Path, max_bytes: u64) -> Result<Vec<u8>, RendererError> {
    let file = fs::File::open(path).map_err(|_| artifact_io("Artifact is unreadable."))?;
    let metadata = file
        .metadata()
        .map_err(|_| artifact_io("Artifact metadata is unreadable."))?;
    if metadata.len() > max_bytes.saturating_add(1) {
        return Err(manifest_invalid(
            "Artifact exceeds max_artifact_bytes.",
            Vec::new(),
        ));
    }
    let limit = usize::try_from(max_bytes.saturating_add(1)).unwrap_or(usize::MAX);
    let mut bytes = Vec::new();
    file.take(limit as u64)
        .read_to_end(&mut bytes)
        .map_err(|_| artifact_io("Artifact is unreadable."))?;
    Ok(bytes)
}

fn sanitize_extension(path: &str) -> Option<&'static str> {
    match Path::new(path)
        .extension()
        .and_then(|extension| extension.to_str())
        .map(str::to_ascii_lowercase)
        .as_deref()
    {
        Some("html" | "htm") => Some("html"),
        Some("css") => Some("css"),
        Some("svg") => Some("svg"),
        _ => None,
    }
}

fn sanitize_kind(mime: &str, path: &str) -> Option<&'static str> {
    match mime {
        "text/html" => Some("html"),
        "text/css" => Some("css"),
        "image/svg+xml" => Some("svg"),
        _ => sanitize_extension(path),
    }
}

fn maybe_sanitize_artifact(
    artifact: &RenderArtifact,
    bytes: Vec<u8>,
    policy: &RendererSanitizerPolicy,
    request: &RenderRequest,
    file_path: &Path,
) -> Result<(Vec<u8>, Option<RendererSanitizationReport>), RendererError> {
    let Some(kind) = sanitize_kind(&artifact.mime, &artifact.path) else {
        return Ok((bytes, None));
    };
    let input_digest = compute_artifact_digest(&bytes);
    if u64::try_from(bytes.len()).unwrap_or(u64::MAX) > policy.max_input_bytes {
        return Err(manifest_invalid(
            "Preview artifact exceeds sanitizer input cap.",
            vec![artifact.path.clone()],
        ));
    }
    let max_output = usize::try_from(
        policy
            .max_output_bytes
            .min(request.limits.max_artifact_bytes),
    )
    .unwrap_or(usize::MAX);
    let text = String::from_utf8_lossy(&bytes);
    let outcome = match kind {
        "html" => sanitize_html(&text, max_output),
        "css" => sanitize_css(&text, max_output),
        _ => sanitize_svg(&text, max_output),
    }
    .map_err(|error| match error {
        SanitizeError::OutputTooLarge => manifest_invalid(
            "Sanitized preview exceeds the output byte cap.",
            vec![artifact.path.clone()],
        ),
    })?;
    let output_bytes = outcome.output.into_bytes();
    let output_digest = compute_artifact_digest(&output_bytes);
    if output_digest.sha256 != input_digest.sha256 {
        write_file_atomic(file_path, &output_bytes)?;
    }
    let report = RendererSanitizationReport {
        path: artifact.path.clone(),
        kind: artifact.kind,
        input_sha256: atrium_contracts::ids::Sha256Hash::parse(&input_digest.sha256)
            .map_err(|_| hash_mismatch("Artifact hash formatting failed."))?,
        input_size_bytes: input_digest.size_bytes,
        output_sha256: atrium_contracts::ids::Sha256Hash::parse(&output_digest.sha256)
            .map_err(|_| hash_mismatch("Artifact hash formatting failed."))?,
        output_size_bytes: output_digest.size_bytes,
        warnings: outcome.warnings,
        changed: outcome.changed || output_digest.sha256 != input_digest.sha256,
        policy_version: policy.policy_version,
    };
    Ok((output_bytes, Some(report)))
}

fn write_file_atomic(path: &Path, bytes: &[u8]) -> Result<(), RendererError> {
    let parent = path
        .parent()
        .ok_or_else(|| artifact_io("Artifact path is invalid."))?;
    let file_name = path
        .file_name()
        .and_then(|name| name.to_str())
        .ok_or_else(|| artifact_io("Artifact path is invalid."))?;
    let temp_name = format!(".{file_name}.atrium-sanitize.tmp");
    let temp_path = parent.join(temp_name);
    fs::write(&temp_path, bytes).map_err(|_| artifact_io("Failed to write sanitized artifact."))?;
    #[cfg(windows)]
    {
        let _ = fs::remove_file(path);
    }
    fs::rename(&temp_path, path)
        .map_err(|_| artifact_io("Failed to replace sanitized artifact."))?;
    Ok(())
}

fn add_sanitization_metadata(
    manifest: &mut RenderManifest,
    reports: &[RendererSanitizationReport],
    extra_warnings: &[String],
) {
    let csp = RendererPreviewCsp::default();
    let changed_paths: Vec<serde_json::Value> = reports
        .iter()
        .filter(|report| report.changed)
        .map(|report| serde_json::Value::String(report.path.clone()))
        .collect();
    let report_values: Vec<serde_json::Value> = reports
        .iter()
        .filter_map(|report| serde_json::to_value(report).ok())
        .collect();
    let mut sanitization = serde_json::Map::new();
    sanitization.insert(
        "policy_version".to_owned(),
        serde_json::Value::from(atrium_contracts::renderer::RENDERER_SANITIZER_POLICY_VERSION),
    );
    sanitization.insert(
        "changed_artifacts".to_owned(),
        serde_json::Value::Array(changed_paths),
    );
    sanitization.insert(
        "reports".to_owned(),
        serde_json::Value::Array(report_values),
    );
    if let Ok(csp_value) = serde_json::to_value(csp) {
        sanitization.insert("csp".to_owned(), csp_value);
    }
    sanitization.insert(
        "warning_count".to_owned(),
        serde_json::Value::from(extra_warnings.len()),
    );
    manifest.metadata.insert(
        "sanitization".to_owned(),
        serde_json::Value::Object(sanitization),
    );
}

fn sanitize_manifest_text(
    manifest: &mut RenderManifest,
    redactor: &DiagnosticsRedactor,
    extra_warnings: &[String],
) {
    let mut warnings: Vec<String> = Vec::new();
    for warning in manifest
        .warnings
        .iter()
        .chain(extra_warnings.iter())
        .map(|warning| redactor.redact(warning, Some(500)))
    {
        if !warnings.contains(&warning) && warnings.len() < 100 {
            warnings.push(warning);
        }
    }
    manifest.warnings = warnings;
    for variant in &mut manifest.variants {
        let mut variant_warnings: Vec<String> = Vec::new();
        for warning in variant
            .warnings
            .iter()
            .map(|warning| redactor.redact(warning, Some(500)))
        {
            if !variant_warnings.contains(&warning) && variant_warnings.len() < 50 {
                variant_warnings.push(warning);
            }
        }
        variant.warnings = variant_warnings;
    }
    let mut metadata = serde_json::Map::new();
    for (key, value) in &manifest.metadata {
        let safe_key = redactor.redact(key, Some(128));
        metadata.insert(safe_key, redactor.redact_json(value));
    }
    manifest.metadata = metadata;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn helper_kind_mapping_compiles() {
        assert_eq!(sanitize_kind("text/html", "a.bin"), Some("html"));
        assert_eq!(
            sanitize_kind("application/octet-stream", "a.CSS"),
            Some("css")
        );
        assert_eq!(sanitize_kind("image/svg+xml", "x"), Some("svg"));
        assert!(atrium_core::renderer::is_valid_sha256_wire(
            &compute_artifact_digest(b"x").sha256
        ));
    }
}
