//! Protocol limit projection and validation helpers built on `atrium-core` renderer rules.

use atrium_contracts::renderer::RenderLimits;
use atrium_core::renderer::{
    LimitViolation, RendererLimitCaps, RendererLimits, validate_render_limits,
};

/// Converts wire protocol limits to the pure core rule projection.
#[must_use]
pub fn to_core_limits(limits: &RenderLimits) -> RendererLimits {
    RendererLimits {
        wall_timeout_ms: limits.wall_timeout_ms,
        cpu_seconds: limits.cpu_seconds,
        memory_bytes: limits.memory_bytes,
        address_space_bytes: limits.address_space_bytes,
        max_artifacts: limits.max_artifacts,
        max_artifact_bytes: limits.max_artifact_bytes,
        max_total_artifact_bytes: limits.max_total_artifact_bytes,
        max_output_bytes: limits.max_output_bytes,
    }
}

/// Default server-side caps bounding adapter-requested limits.
#[must_use]
pub fn default_limit_caps() -> RendererLimitCaps {
    RendererLimitCaps::default()
}

/// Validates wire protocol limits against the default server caps.
///
/// # Errors
///
/// Returns every [`LimitViolation`] found by the shared core rules.
pub fn validate_limits(limits: &RenderLimits) -> Result<(), Vec<LimitViolation>> {
    validate_limits_with_caps(limits, &default_limit_caps())
}

/// Validates wire protocol limits against explicit server caps.
///
/// # Errors
///
/// Returns every [`LimitViolation`] found by the shared core rules.
pub fn validate_limits_with_caps(
    limits: &RenderLimits,
    caps: &RendererLimitCaps,
) -> Result<(), Vec<LimitViolation>> {
    validate_render_limits(&to_core_limits(limits), caps)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_limits_pass_and_low_address_space_fails() {
        let limits = RenderLimits::default();
        assert!(validate_limits(&limits).is_ok());
        let mut low = limits;
        low.address_space_bytes = 1024;
        let issues = validate_limits(&low).unwrap_err();
        assert!(
            issues
                .iter()
                .any(|issue| issue.path() == "/address_space_bytes")
        );
    }
}
