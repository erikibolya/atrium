//! Renderer adapter registration, descriptor lookup and version reporting.
//!
//! Adapter discovery is explicit and deterministic: callers register adapters by name, semver and
//! supported protocol versions with a concrete local executable path/argv. Unknown or
//! version-mismatched adapters fail as `renderer_stale_build` (infrastructure) and protocol
//! mismatches as `protocol_unsupported`, never by silently falling back to another adapter.

use std::path::{Path, PathBuf};

use atrium_contracts::renderer::{
    RENDERER_PROTOCOL_VERSION, RenderAction, RendererAdapter, RendererAdapterPackage,
    RendererRegistration,
};
use atrium_contracts::validation::Validate as _;
use atrium_core::renderer::{
    AdapterRegistration, AdapterSelectionError, SemVer, VersionConstraint, normalize_registrations,
    select_adapter, validate_protocol_compatibility,
};

/// First-party `static-html` adapter name.
pub const STATIC_HTML_ADAPTER_NAME: &str = "static-html";
/// First-party `static-html` adapter version (compile/package version of this crate).
pub const STATIC_HTML_ADAPTER_VERSION: &str = env!("CARGO_PKG_VERSION");
/// First-party `playwright-web` adapter name.
pub const PLAYWRIGHT_WEB_ADAPTER_NAME: &str = "playwright-web";
/// First-party `playwright-web` adapter version (compile/package version of this crate).
pub const PLAYWRIGHT_WEB_ADAPTER_VERSION: &str = env!("CARGO_PKG_VERSION");
/// First-party `blazor-static` adapter name.
pub const BLAZOR_STATIC_ADAPTER_NAME: &str = "blazor-static";
/// First-party `blazor-static` adapter version (compile/package version of this crate).
pub const BLAZOR_STATIC_ADAPTER_VERSION: &str = env!("CARGO_PKG_VERSION");

/// Registered adapter descriptor with its local executable invocation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AdapterDescriptor {
    /// Adapter name.
    pub name: RendererAdapter,
    /// Adapter semver string (validated strict semver).
    pub version: String,
    /// Supported protocol major versions (sorted/deduplicated).
    pub protocol_versions: Vec<u32>,
    /// Supported actions.
    pub actions: Vec<RenderAction>,
    /// Local executable path (never returned in API/wire payloads).
    pub program: PathBuf,
    /// Fixed adapter arguments (never shell-interpreted).
    pub args: Vec<String>,
}

impl AdapterDescriptor {
    /// Creates and validates a descriptor.
    ///
    /// # Errors
    ///
    /// Returns [`RegistryError`] for invalid semver/protocol/args or a non-substantive name.
    pub fn new(
        name: RendererAdapter,
        version: impl Into<String>,
        protocol_versions: Vec<u32>,
        actions: Vec<RenderAction>,
        program: PathBuf,
        args: Vec<String>,
    ) -> Result<Self, RegistryError> {
        let version = version.into();
        let descriptor = Self {
            name,
            version,
            protocol_versions,
            actions,
            program,
            args,
        };
        descriptor.validate()?;
        Ok(descriptor)
    }

    /// Validates the descriptor fields.
    ///
    /// # Errors
    ///
    /// Returns [`RegistryError::InvalidDescriptor`] with a fixed message.
    pub fn validate(&self) -> Result<(), RegistryError> {
        let package = RendererAdapterPackage {
            name: self.name,
            version: self.version.clone(),
            protocol_version: self
                .protocol_versions
                .first()
                .copied()
                .unwrap_or(RENDERER_PROTOCOL_VERSION),
            actions: self.actions.clone(),
            executable: adapter_executable_label(self.name).to_owned(),
        };
        if let Err(issues) = package.validate() {
            let _ = issues;
            return Err(RegistryError::InvalidDescriptor(
                "Adapter descriptor failed validation.".to_owned(),
            ));
        }
        if self.protocol_versions.is_empty() || self.protocol_versions.contains(&0) {
            return Err(RegistryError::InvalidDescriptor(
                "Adapter descriptor protocol versions are invalid.".to_owned(),
            ));
        }
        if self.actions.is_empty() {
            return Err(RegistryError::InvalidDescriptor(
                "Adapter descriptor has no supported actions.".to_owned(),
            ));
        }
        if self.args.iter().any(|arg| arg.contains('\0')) {
            return Err(RegistryError::InvalidDescriptor(
                "Adapter descriptor arguments contain NUL.".to_owned(),
            ));
        }
        Ok(())
    }

    /// Returns true when the adapter supports the given action.
    #[must_use]
    pub fn supports(&self, action: RenderAction) -> bool {
        self.actions.contains(&action)
    }

    /// Wire registration entry for worker heartbeat/capabilities.
    #[must_use]
    pub fn registration(&self) -> RendererRegistration {
        RendererRegistration {
            name: self.name,
            adapter_version: self.version.clone(),
            protocol_versions: self.protocol_versions.clone(),
        }
    }
}

/// Registry error.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RegistryError {
    /// Descriptor validation failed (fixed message).
    InvalidDescriptor(String),
    /// Duplicate adapter registration.
    DuplicateAdapter(String),
}

impl std::fmt::Display for RegistryError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::InvalidDescriptor(message) => formatter.write_str(message),
            Self::DuplicateAdapter(name) => write!(formatter, "duplicate adapter `{name}`"),
        }
    }
}

/// Deterministic adapter registry.
#[derive(Debug, Clone, Default)]
pub struct RendererRegistry {
    adapters: Vec<AdapterDescriptor>,
}

impl RendererRegistry {
    /// Creates an empty registry.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Registers an adapter descriptor (deterministically sorted by adapter name).
    ///
    /// # Errors
    ///
    /// Returns [`RegistryError`] for invalid or duplicate descriptors.
    pub fn register(&mut self, descriptor: AdapterDescriptor) -> Result<(), RegistryError> {
        descriptor.validate()?;
        let name = adapter_name(descriptor.name).to_owned();
        if self
            .adapters
            .iter()
            .any(|existing| adapter_name(existing.name) == name)
        {
            return Err(RegistryError::DuplicateAdapter(name));
        }
        // Validate with shared core rules.
        let registrations: Vec<AdapterRegistration> = self
            .adapters
            .iter()
            .chain(std::iter::once(&descriptor))
            .map(|entry| AdapterRegistration {
                name: adapter_name(entry.name).to_owned(),
                version: SemVer::parse(&entry.version).unwrap_or(SemVer {
                    major: 0,
                    minor: 0,
                    patch: 0,
                }),
                protocol_versions: entry.protocol_versions.clone(),
            })
            .collect();
        normalize_registrations(&registrations).map_err(|error| {
            if let AdapterSelectionError::DuplicateRegistration(name) = error {
                RegistryError::DuplicateAdapter(name)
            } else {
                RegistryError::InvalidDescriptor(error.to_string())
            }
        })?;
        self.adapters.push(descriptor);
        self.adapters.sort_by(|left, right| {
            adapter_name(left.name)
                .cmp(adapter_name(right.name))
                .then_with(|| left.version.cmp(&right.version))
        });
        Ok(())
    }

    /// Creates a registry containing the first-party `static-html` adapter executable.
    ///
    /// # Errors
    ///
    /// Returns [`RegistryError`] when the descriptor is invalid.
    pub fn with_static_html(program: PathBuf) -> Result<Self, RegistryError> {
        let mut registry = Self::new();
        registry.register(AdapterDescriptor::new(
            RendererAdapter::StaticHtml,
            STATIC_HTML_ADAPTER_VERSION,
            vec![RENDERER_PROTOCOL_VERSION],
            vec![RenderAction::Validate, RenderAction::Render],
            program,
            Vec::new(),
        )?)?;
        Ok(registry)
    }

    /// Creates a registry containing the first-party `playwright-web` adapter executable.
    ///
    /// # Errors
    ///
    /// Returns [`RegistryError`] when the descriptor is invalid.
    pub fn with_playwright_web(program: PathBuf) -> Result<Self, RegistryError> {
        let mut registry = Self::new();
        registry.register(AdapterDescriptor::new(
            RendererAdapter::PlaywrightWeb,
            PLAYWRIGHT_WEB_ADAPTER_VERSION,
            vec![RENDERER_PROTOCOL_VERSION],
            vec![RenderAction::Validate, RenderAction::Render],
            program,
            Vec::new(),
        )?)?;
        Ok(registry)
    }

    /// Creates a registry containing the first-party `blazor-static` adapter executable.
    ///
    /// # Errors
    ///
    /// Returns [`RegistryError`] when the descriptor is invalid.
    pub fn with_blazor_static(program: PathBuf) -> Result<Self, RegistryError> {
        let mut registry = Self::new();
        registry.register(AdapterDescriptor::new(
            RendererAdapter::BlazorStatic,
            BLAZOR_STATIC_ADAPTER_VERSION,
            vec![RENDERER_PROTOCOL_VERSION],
            vec![RenderAction::Validate, RenderAction::Render],
            program,
            Vec::new(),
        )?)?;
        Ok(registry)
    }

    /// Returns registered descriptors in deterministic order.
    #[must_use]
    pub fn descriptors(&self) -> &[AdapterDescriptor] {
        &self.adapters
    }

    /// Wire registrations for worker capabilities/version reporting.
    #[must_use]
    pub fn registrations(&self) -> Vec<RendererRegistration> {
        self.adapters
            .iter()
            .map(AdapterDescriptor::registration)
            .collect()
    }

    /// Selects an adapter by name, protocol version and semver constraint string (default any).
    ///
    /// # Errors
    ///
    /// Returns [`AdapterSelectionError`] for unknown/stale/protocol-mismatched adapters or a
    /// malformed constraint.
    pub fn select(
        &self,
        name: RendererAdapter,
        protocol_version: u32,
        constraint: &str,
    ) -> Result<&AdapterDescriptor, AdapterSelectionError> {
        let name_text = adapter_name(name);
        let constraint = VersionConstraint::parse(constraint).map_err(|_| {
            AdapterSelectionError::InvalidRegistration(
                "adapter version constraint is invalid".to_owned(),
            )
        })?;
        // Validate exact protocol compatibility first so mismatches report protocol_unsupported.
        validate_protocol_compatibility(protocol_version, &[RENDERER_PROTOCOL_VERSION]).map_err(
            |_| AdapterSelectionError::UnsupportedProtocol {
                adapter: name_text.to_owned(),
                requested: protocol_version,
                supported: vec![RENDERER_PROTOCOL_VERSION],
            },
        )?;
        let registrations: Vec<AdapterRegistration> = self
            .adapters
            .iter()
            .filter_map(|entry| {
                Some(AdapterRegistration {
                    name: adapter_name(entry.name).to_owned(),
                    version: SemVer::parse(&entry.version)?,
                    protocol_versions: entry.protocol_versions.clone(),
                })
            })
            .collect();
        let registration =
            select_adapter(&registrations, name_text, protocol_version, &constraint)?;
        self.adapters
            .iter()
            .find(|entry| {
                adapter_name(entry.name) == registration.name
                    && entry.version == registration.version.to_string()
            })
            .ok_or_else(|| AdapterSelectionError::UnknownAdapter(name_text.to_owned()))
    }

    /// Reports whether an adapter is registered.
    #[must_use]
    pub fn contains(&self, name: RendererAdapter) -> bool {
        self.adapters.iter().any(|entry| entry.name == name)
    }
}

/// Wire name for a renderer adapter.
#[must_use]
pub const fn adapter_name(adapter: RendererAdapter) -> &'static str {
    match adapter {
        RendererAdapter::StaticHtml => "static-html",
        RendererAdapter::PlaywrightWeb => "playwright-web",
        RendererAdapter::BlazorStatic => "blazor-static",
    }
}

/// Package manifest descriptor for the first-party `static-html` adapter.
#[must_use]
pub fn static_html_package() -> RendererAdapterPackage {
    RendererAdapterPackage {
        name: RendererAdapter::StaticHtml,
        version: STATIC_HTML_ADAPTER_VERSION.to_owned(),
        protocol_version: RENDERER_PROTOCOL_VERSION,
        actions: vec![RenderAction::Validate, RenderAction::Render],
        executable: adapter_executable_label(RendererAdapter::StaticHtml).to_owned(),
    }
}

/// Package manifest descriptor for the first-party `playwright-web` adapter.
#[must_use]
pub fn playwright_web_package() -> RendererAdapterPackage {
    RendererAdapterPackage {
        name: RendererAdapter::PlaywrightWeb,
        version: PLAYWRIGHT_WEB_ADAPTER_VERSION.to_owned(),
        protocol_version: RENDERER_PROTOCOL_VERSION,
        actions: vec![RenderAction::Validate, RenderAction::Render],
        executable: adapter_executable_label(RendererAdapter::PlaywrightWeb).to_owned(),
    }
}

/// Package manifest descriptor for the first-party `blazor-static` adapter.
#[must_use]
pub fn blazor_static_package() -> RendererAdapterPackage {
    RendererAdapterPackage {
        name: RendererAdapter::BlazorStatic,
        version: BLAZOR_STATIC_ADAPTER_VERSION.to_owned(),
        protocol_version: RENDERER_PROTOCOL_VERSION,
        actions: vec![RenderAction::Validate, RenderAction::Render],
        executable: adapter_executable_label(RendererAdapter::BlazorStatic).to_owned(),
    }
}

/// Logical executable file name for a first-party adapter.
#[must_use]
pub const fn adapter_executable_label(adapter: RendererAdapter) -> &'static str {
    match adapter {
        RendererAdapter::StaticHtml => "atrium-renderer-static-html",
        RendererAdapter::PlaywrightWeb => "atrium-renderer-playwright-web",
        RendererAdapter::BlazorStatic => "atrium-renderer-blazor-static",
    }
}

/// Finds the first executable candidate matching a file name in the given directories.
#[must_use]
pub fn find_adapter_executable(dirs: &[PathBuf], label: &str) -> Option<PathBuf> {
    let names: Vec<String> = if cfg!(windows) {
        vec![format!("{label}.exe"), label.to_owned()]
    } else {
        vec![label.to_owned()]
    };
    for dir in dirs {
        for name in &names {
            let candidate = dir.join(name);
            if executable_exists(&candidate) {
                return Some(candidate);
            }
        }
    }
    None
}

/// Returns true when `program` is an executable regular file.
#[must_use]
pub fn executable_exists(program: &Path) -> bool {
    let Ok(metadata) = program.metadata() else {
        return false;
    };
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        if metadata.permissions().mode() & 0o111 == 0 {
            return false;
        }
    }
    metadata.is_file()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[cfg(unix)]
    fn adapter_discovery_requires_a_regular_executable() {
        let package = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        assert_eq!(find_adapter_executable(&[package], "Cargo.toml"), None);
        assert!(executable_exists(&std::env::current_exe().unwrap()));
    }

    #[test]
    fn static_html_registration_and_selection_are_deterministic() {
        let mut registry =
            RendererRegistry::with_static_html(PathBuf::from("/opt/atrium/static-html")).unwrap();
        assert_eq!(registry.descriptors().len(), 1);
        let descriptor = &registry.descriptors()[0];
        assert_eq!(descriptor.name, RendererAdapter::StaticHtml);
        assert_eq!(descriptor.version, STATIC_HTML_ADAPTER_VERSION);
        assert_eq!(descriptor.protocol_versions, vec![1]);
        assert!(descriptor.supports(RenderAction::Validate));
        assert!(descriptor.supports(RenderAction::Render));
        let registrations = registry.registrations();
        assert_eq!(registrations.len(), 1);
        assert_eq!(
            registrations[0].adapter_version,
            STATIC_HTML_ADAPTER_VERSION
        );
        let selected = registry
            .select(RendererAdapter::StaticHtml, 1, "^0.1.0")
            .unwrap();
        assert_eq!(selected.name, RendererAdapter::StaticHtml);
        assert!(matches!(
            registry.select(RendererAdapter::StaticHtml, 1, "=9.9.9"),
            Err(AdapterSelectionError::VersionMismatch { .. })
        ));
        assert!(matches!(
            registry.select(RendererAdapter::StaticHtml, 2, "*"),
            Err(AdapterSelectionError::UnsupportedProtocol { .. })
        ));
        assert!(matches!(
            registry.select(RendererAdapter::PlaywrightWeb, 1, "*"),
            Err(AdapterSelectionError::UnknownAdapter(_))
        ));
        assert!(registry.register(descriptor.clone()).is_err());
        let package = static_html_package();
        assert!(package.validate().is_ok());
        assert!(package.actions.contains(&RenderAction::Render));
    }

    #[test]
    fn invalid_descriptor_is_rejected() {
        let descriptor = AdapterDescriptor {
            name: RendererAdapter::StaticHtml,
            version: "latest".to_owned(),
            protocol_versions: vec![1],
            actions: vec![RenderAction::Render],
            program: PathBuf::from("x"),
            args: Vec::new(),
        };
        assert!(matches!(
            descriptor.validate(),
            Err(RegistryError::InvalidDescriptor(_))
        ));
        let descriptor = AdapterDescriptor {
            name: RendererAdapter::StaticHtml,
            version: "0.1.0".to_owned(),
            protocol_versions: vec![1],
            actions: vec![RenderAction::Render],
            program: PathBuf::from("x"),
            args: vec!["a\0b".to_owned()],
        };
        assert!(descriptor.validate().is_err());
    }
}
