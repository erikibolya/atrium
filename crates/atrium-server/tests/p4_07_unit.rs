//! P4-07 pure unit tests: preview CSP/header contract, preview config/live-preview flag defaults,
//! origin validation and additive preview DTO validation.

use atrium_contracts::preview::{
    LivePreviewContract, PREVIEW_LIVE_ENABLED_ENV, PREVIEW_ORIGIN_ENV, PreviewArtifactState,
    PreviewCspMetadata, PreviewDeliveryMode, PreviewHeaderContract,
};
use atrium_contracts::renderer::RENDER_PREVIEW_CSP;
use atrium_contracts::validation::Validate;
use atrium_server::preview::{PreviewConfig, build_preview_csp_metadata, preview_header_contract};

#[test]
fn preview_config_defaults_live_preview_disabled_and_no_dedicated_origin() {
    let config = PreviewConfig::from_lookup(|_| None);
    assert!(!config.live_preview_enabled);
    assert!(config.preview_origin.is_none());
    assert_eq!(
        config.delivery(),
        PreviewDeliveryMode::SandboxedIframeApiOrigin
    );
    let contract = config.live_contract();
    assert!(!contract.enabled);
    assert!(!contract.default_enabled);
    assert!(contract.requires_auth);
    assert!(!contract.tokens_in_url_allowed);
    assert!(contract.sandboxed_execution_required);
    assert!(!contract.network_egress_default);
    assert!(contract.validate().is_ok());
    assert!(!config.live_preview_available());
}

#[test]
fn preview_config_parses_origin_and_live_flag_strictly() {
    let config = PreviewConfig::from_lookup(|name| match name {
        PREVIEW_ORIGIN_ENV => Some("https://preview.example.test:8443".to_owned()),
        PREVIEW_LIVE_ENABLED_ENV => Some("true".to_owned()),
        _ => None,
    });
    assert!(config.live_preview_enabled);
    assert_eq!(
        config.preview_origin.as_deref(),
        Some("https://preview.example.test:8443")
    );
    assert_eq!(
        config.delivery(),
        PreviewDeliveryMode::DedicatedPreviewOrigin
    );
    assert!(config.live_preview_available());
    let contract = config.live_contract();
    assert!(contract.enabled);
    assert_eq!(
        contract.origin.as_deref(),
        Some("https://preview.example.test:8443")
    );
    assert!(contract.validate().is_ok());

    // Invalid origin is ignored (safe fallback to API-origin sandboxed iframe).
    let invalid_origin = PreviewConfig::from_lookup(|name| match name {
        PREVIEW_ORIGIN_ENV => Some("https://preview.example.test/path?token=secret".to_owned()),
        PREVIEW_LIVE_ENABLED_ENV => Some("1".to_owned()),
        _ => None,
    });
    assert!(invalid_origin.preview_origin.is_none());
    assert!(invalid_origin.live_preview_enabled);
    assert!(!invalid_origin.live_preview_available());
    assert!(!invalid_origin.live_contract().enabled);

    // Invalid boolean fails closed (disabled).
    let invalid_bool = PreviewConfig::from_lookup(|name| match name {
        PREVIEW_LIVE_ENABLED_ENV => Some("yes".to_owned()),
        _ => None,
    });
    assert!(!invalid_bool.live_preview_enabled);
}

#[test]
fn preview_csp_and_header_contract_are_exact_and_not_loosenable() {
    let csp = build_preview_csp_metadata();
    assert_eq!(csp, PreviewCspMetadata::default());
    assert_eq!(csp.policy, RENDER_PREVIEW_CSP);
    assert!(csp.sandboxed_iframe);
    assert!(!csp.allow_scripts);
    assert!(!csp.allow_same_origin);
    assert_eq!(csp.iframe_sandbox, "");
    assert!(csp.validate().is_ok());

    let headers = preview_header_contract();
    assert_eq!(headers, PreviewHeaderContract::default());
    assert_eq!(headers.content_security_policy, RENDER_PREVIEW_CSP);
    assert_eq!(headers.x_content_type_options, "nosniff");
    assert_eq!(headers.cross_origin_resource_policy, "same-origin");
    assert_eq!(headers.cache_control, "no-store");
    assert_eq!(headers.content_disposition, "inline");
    assert!(headers.validate().is_ok());

    let loose = PreviewCspMetadata {
        policy: "default-src *; script-src 'unsafe-inline' 'unsafe-eval'; frame-ancestors *"
            .to_owned(),
        ..csp
    };
    assert!(loose.validate().is_err());
    let scripted = PreviewCspMetadata {
        allow_scripts: true,
        ..Default::default()
    };
    assert!(scripted.validate().is_err());
    let same_origin = PreviewCspMetadata {
        allow_same_origin: true,
        ..Default::default()
    };
    assert!(same_origin.validate().is_err());
    let sandbox_tokens = PreviewCspMetadata {
        iframe_sandbox: "allow-scripts allow-same-origin".to_owned(),
        ..Default::default()
    };
    assert!(sandbox_tokens.validate().is_err());
    let cached = PreviewHeaderContract {
        cache_control: "public, max-age=86400".to_owned(),
        ..Default::default()
    };
    assert!(cached.validate().is_err());
}

#[test]
fn live_preview_contract_rejects_unsafe_configs() {
    let disabled = LivePreviewContract::disabled();
    assert!(disabled.validate().is_ok());
    let unauth = LivePreviewContract {
        requires_auth: false,
        ..disabled.clone()
    };
    assert!(unauth.validate().is_err());
    let token_url = LivePreviewContract {
        tokens_in_url_allowed: true,
        ..disabled.clone()
    };
    assert!(token_url.validate().is_err());
    let default_on = LivePreviewContract {
        default_enabled: true,
        ..disabled.clone()
    };
    assert!(default_on.validate().is_err());
    let egress = LivePreviewContract {
        network_egress_default: true,
        ..disabled
    };
    assert!(egress.validate().is_err());

    let enabled = LivePreviewContract::enabled_with_origin("http://127.0.0.1:4173".to_owned());
    assert!(enabled.validate().is_ok());
    let bad_origin = LivePreviewContract {
        origin: Some("https://user:pass@preview.example.test".to_owned()),
        ..enabled
    };
    assert!(bad_origin.validate().is_err());
}

#[test]
fn preview_states_and_rebuild_states_serialize_snake_case() {
    for (state, label) in [
        (PreviewArtifactState::Available, "available"),
        (PreviewArtifactState::Missing, "missing"),
        (PreviewArtifactState::Deleted, "deleted"),
        (PreviewArtifactState::Purged, "purged"),
        (PreviewArtifactState::Corrupt, "corrupt"),
    ] {
        assert_eq!(state.as_str(), label);
        assert_eq!(
            serde_json::to_value(state).expect("serialize"),
            serde_json::json!(label)
        );
    }
    assert!(PreviewArtifactState::Available.is_available());
    assert!(!PreviewArtifactState::Missing.is_available());
}
