//! Lease-bound artifact upload interface for the worker renderer bridge.
//!
//! The server is the only durable artifact authority (P4-01 shared blob store). The worker
//! renderer bridge never writes server storage directly: it hands each verified/sanitized
//! artifact to a [`RenderArtifactUploader`] with the active lease credentials and waits for an
//! artifact reference. No upload is attempted after lease loss/cancellation and an uploader
//! failure is classified as infrastructure `artifact_io_failed`.

use std::fmt;
use std::future::Future;
use std::path::PathBuf;
use std::pin::Pin;

use atrium_contracts::ids::{ArtifactId, CommandId, LeaseId, ProjectId};
use atrium_contracts::renderer::RenderArtifactKind;
use atrium_contracts::worker::WorkerArtifactRef;

/// Request passed to an artifact uploader for one verified artifact file.
pub struct RenderArtifactUploadRequest {
    /// Project owning the artifacts.
    pub project_id: ProjectId,
    /// Active command id (idempotency correlation).
    pub command_id: CommandId,
    /// Active lease id.
    pub lease_id: LeaseId,
    /// Active lease credential (never logged or placed in URLs by uploaders).
    pub lease_token: String,
    /// Validated relative output prefix from the command payload.
    pub output_prefix: String,
    /// Manifest-relative artifact path under the render output directory.
    pub artifact_path: String,
    /// Logical upload path (`<output_prefix>/<artifact_path>`).
    pub upload_path: String,
    /// Artifact kind.
    pub kind: RenderArtifactKind,
    /// Lowercase MIME type.
    pub mime: String,
    /// Verified `sha256:<64 lower hex>` content hash.
    pub sha256: String,
    /// Verified byte size.
    pub size_bytes: u64,
    /// Optional owning variant id.
    pub variant_id: Option<String>,
    /// Workspace-local file path (valid only while the render outcome is alive).
    pub file_path: PathBuf,
}

impl fmt::Debug for RenderArtifactUploadRequest {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("RenderArtifactUploadRequest")
            .field("project_id", &self.project_id)
            .field("command_id", &self.command_id)
            .field("lease_id", &self.lease_id)
            .field("lease_token", &"[REDACTED]")
            .field("output_prefix", &self.output_prefix)
            .field("artifact_path", &self.artifact_path)
            .field("upload_path", &self.upload_path)
            .field("kind", &self.kind)
            .field("mime", &self.mime)
            .field("sha256", &self.sha256)
            .field("size_bytes", &self.size_bytes)
            .field("variant_id", &self.variant_id)
            .field("file_path", &"[WORKDIR]")
            .finish()
    }
}

/// Successful upload receipt with the artifact reference reported in the command result.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UploadedRenderArtifact {
    /// Server artifact metadata id when persisted.
    pub artifact_id: Option<ArtifactId>,
    /// Worker artifact reference for the result envelope.
    pub artifact: WorkerArtifactRef,
}

/// Fixed, secret-free upload failure returned by an uploader.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ArtifactUploadError {
    /// Bounded safe message (no secrets/host paths).
    pub message: String,
    /// Advisory retryability.
    pub retryable: bool,
}

impl ArtifactUploadError {
    /// Creates a fixed upload error.
    #[must_use]
    pub fn new(message: impl Into<String>, retryable: bool) -> Self {
        Self {
            message: atrium_core::redaction::bound_text(&message.into(), 500),
            retryable,
        }
    }
}

/// Boxed future returned by [`RenderArtifactUploader::upload_artifact`].
pub type ArtifactUploadFuture<'a> =
    Pin<Box<dyn Future<Output = Result<UploadedRenderArtifact, ArtifactUploadError>> + Send + 'a>>;

/// Lease-bound artifact uploader callback implemented by the P4-01 worker ingestion transport.
pub trait RenderArtifactUploader: Send + Sync + 'static {
    /// Uploads one artifact file under the active lease and returns its artifact reference.
    fn upload_artifact(&self, request: RenderArtifactUploadRequest) -> ArtifactUploadFuture<'_>;
}

/// Fail-closed uploader used until the P4-01 lease-authorized worker ingestion transport is wired.
///
/// It never pretends an upload succeeded and never stores artifacts locally on the worker.
#[derive(Debug, Clone, Copy, Default)]
pub struct UnconfiguredRenderArtifactUploader;

impl RenderArtifactUploader for UnconfiguredRenderArtifactUploader {
    fn upload_artifact(&self, request: RenderArtifactUploadRequest) -> ArtifactUploadFuture<'_> {
        Box::pin(async move {
            let _ = request;
            Err(ArtifactUploadError::new(
                "Worker artifact upload transport is not configured (P4-01 integration required).",
                false,
            ))
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn request_debug_redacts_lease_token_and_host_path() {
        let request = RenderArtifactUploadRequest {
            project_id: ProjectId::parse("0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e00").unwrap(),
            command_id: CommandId::parse("0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e10").unwrap(),
            lease_id: LeaseId::parse("0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e11").unwrap(),
            lease_token: "TEST_LeaseSecret_123".to_owned(),
            output_prefix: "out".to_owned(),
            artifact_path: "variants/desktop/index.html".to_owned(),
            upload_path: "out/variants/desktop/index.html".to_owned(),
            kind: RenderArtifactKind::PreviewHtml,
            mime: "text/html".to_owned(),
            sha256: "sha256:0000000000000000000000000000000000000000000000000000000000000000"
                .to_owned(),
            size_bytes: 10,
            variant_id: Some("desktop".to_owned()),
            file_path: PathBuf::from("/home/eriki/secret/render/out/variants/desktop/index.html"),
        };
        let debug = format!("{request:?}");
        assert!(!debug.contains("TEST_LeaseSecret_123"));
        assert!(!debug.contains("/home/eriki/secret"));
        assert!(debug.contains("[REDACTED]"));
        assert!(debug.contains("[WORKDIR]"));
    }

    #[tokio::test]
    async fn unconfigured_uploader_fails_closed() {
        let uploader = UnconfiguredRenderArtifactUploader;
        let request = RenderArtifactUploadRequest {
            project_id: ProjectId::parse("0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e00").unwrap(),
            command_id: CommandId::parse("0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e10").unwrap(),
            lease_id: LeaseId::parse("0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e11").unwrap(),
            lease_token: "TEST_LeaseSecret_123".to_owned(),
            output_prefix: "out".to_owned(),
            artifact_path: "variants/desktop/index.html".to_owned(),
            upload_path: "out/variants/desktop/index.html".to_owned(),
            kind: RenderArtifactKind::PreviewHtml,
            mime: "text/html".to_owned(),
            sha256: "sha256:0000000000000000000000000000000000000000000000000000000000000000"
                .to_owned(),
            size_bytes: 10,
            variant_id: Some("desktop".to_owned()),
            file_path: PathBuf::from("index.html"),
        };
        let error = uploader.upload_artifact(request).await.unwrap_err();
        assert!(error.message.contains("not configured"));
        assert!(!error.retryable);
    }
}
