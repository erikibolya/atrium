//! Generic design/preview renderer orchestrator, sandbox adapter protocol and shared sanitizer.
//!
//! `atrium-renderer` launches external adapter processes in the worker sandbox and speaks the
//! renderer adapter protocol v1 (`docs/CONTRACTS.md` §7) over NDJSON stdin/stdout:
//!
//! - [`protocol`] runs the bounded NDJSON client with timeouts, output caps, cancellation and
//!   process-group/tree kill;
//! - [`sanitize`] is the central allowlist HTML/CSS/SVG sanitizer and preview CSP metadata used
//!   before storage/serving (also consumed by the `static-html` adapter and P4-07);
//! - [`snapshot`] prepares a sanitized read-only source snapshot from a requested git commit via
//!   bounded `git archive` and a safe tar extractor (no `.git`, untracked/ignored, `.env*`, keys or
//!   credentials);
//! - [`sandbox`] builds bubblewrap/Docker/process launch plans with honest capability detection;
//!   process mode (dev/Windows fallback) is explicitly **not** a security boundary;
//! - [`manifest`] verifies normalized manifests and actual output files (paths, symlinks,
//!   undeclared files, counts/sizes, hashes) and sanitizes HTML/CSS/SVG artifacts;
//! - [`orchestrator`] validates requests, selects adapters via [`registry`], prepares the
//!   workspace, runs the adapter, validates/sanitizes outputs and returns collected artifacts;
//! - [`registry`] provides deterministic adapter registration/version reporting;
//! - [`limits`] maps protocol limits onto the pure `atrium-core` renderer rules.

#![forbid(unsafe_code)]
#![warn(missing_docs)]

pub mod limits;
pub mod manifest;
pub mod orchestrator;
pub mod protocol;
pub mod redact;
pub mod registry;
pub mod sandbox;
pub mod sanitize;
pub mod snapshot;
pub mod workspace;

pub use manifest::{CollectedArtifact, ManifestVerification, verify_and_sanitize_outputs};
pub use orchestrator::{
    Orchestrator, OrchestratorConfig, OrchestratorError, RenderEvent, RenderInvocation,
    RenderOutcome,
};
pub use protocol::{
    AdapterStreamEvent, ProtocolError, ProtocolRunResult, RenderCancelFlag, redact_stderr,
    run_adapter_protocol, supervisor_kill_process_tree,
};
pub use registry::{
    AdapterDescriptor, RegistryError, RendererRegistry, STATIC_HTML_ADAPTER_NAME,
    STATIC_HTML_ADAPTER_VERSION, find_adapter_executable, static_html_package,
};
pub use sandbox::{
    SandboxCapabilities, SandboxConfig, SandboxError, SandboxLaunch, SandboxModeProbe,
    build_sandbox_launch, probe_sandbox_capabilities, sandbox_config_from_lookup,
};
pub use sanitize::{
    CSP_HEADER, SanitizeError, SanitizeOutcome, sanitize_css, sanitize_html, sanitize_svg,
};
pub use snapshot::{SnapshotError, SnapshotOptions, SourceSnapshot, prepare_source_snapshot};
pub use workspace::{RenderWorkspace, WorkspaceError};
