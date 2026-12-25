//! P4-07 preview serving, sanitized CSP delivery and missing-artifact rebuild/recovery.
//!
//! # Preview origin, auth and CSP decision
//!
//! Static design previews are untrusted active content. This module serves them only through
//! authenticated API routes (`session` cookie+CSRF on mutations, GET safe; or PAT with
//! `design:read`/`artifact:read`), always re-sanitizing HTML/CSS/SVG with the shared
//! `atrium-renderer` sanitizer and always attaching the exact restrictive CSP baseline from
//! `docs/SECURITY.md` §4.5. Stored content can never loosen or replace the CSP header, and
//! response headers never expose storage keys, host paths, tokens or content hashes as capability
//! URLs.
//!
//! **Origin decision:** by default (`ATRIUM_PREVIEW_ORIGIN` unset) previews are served from the API
//! origin with `Content-Security-Policy` (`script-src 'none'; connect-src 'none'; ...`),
//! `X-Content-Type-Options: nosniff`, `Cross-Origin-Resource-Policy: same-origin`,
//! `Cache-Control: no-store` and `Content-Disposition: inline`. Clients MUST render preview HTML
//! in an opaque sandboxed iframe (`<iframe sandbox="" ...>`, i.e. no `allow-scripts` and no
//! `allow-same-origin`); the preview descriptor exposes the exact CSP/header contract and an empty
//! iframe sandbox token list. The app session cookie is host-only and HTTP-only; no tokens are
//! ever put in preview URLs or query strings. When an operator configures a dedicated preview
//! origin (`ATRIUM_PREVIEW_ORIGIN=https://preview.example.test`) the descriptor reports
//! `delivery = dedicated_preview_origin` and that origin; reverse-proxy auth/cookie scoping for
//! that origin must use a host-only cookie scoped to the preview origin obtained without tokens
//! in URLs, or an authenticated proxy. Static preview serving works without a dedicated origin.
//!
//! # Live preview host contract (disabled by default)
//!
//! The optional live preview host contract is exposed in [`atrium_contracts::preview::LivePreviewContract`]
//! and [`PreviewConfig`]. `ATRIUM_LIVE_PREVIEW_ENABLED` defaults to false; the stub route
//! `GET /api/v1/preview/live` is authenticated and rejects requests with a typed disabled/
//! not-configured error. When explicitly enabled with a dedicated preview origin that differs
//! from the application origin and `ATRIUM_LIVE_PREVIEW_PROXY_SECRET` (32+ characters), the
//! signed-URL proxy (`live_proxy`) proxies loopback-only live instances through per-session
//! HMAC-signed GET/HEAD URLs without forwarding cookies/authorization, with strict
//! `frame-ancestors` CSP and disabled-by-default semantics. Static sanitized previews stay the
//! default/fallback; live preview never exposes the raw loopback instance URL to browsers.
//!
//! # Missing-artifact recovery
//!
//! [`rebuild`] detects missing/deleted/purged/corrupt variant preview/screenshot/asset artifacts
//! and `pending_rebuild` handoffs, then enqueues idempotent `design.render` rebuild jobs through
//! the existing design render queue with bounded attempts/backoff, transactional audit/events,
//! provenance (`rebuilt_from` + hash-equivalence record) and immutable decisions. No fake
//! variants or artifacts are fabricated; unrecoverable configuration/adapter/source states are
//! reported as typed terminal job states.
//!
//! **Retention/cleanup interaction:** only `ready`/`approved` variants in `variants_ready`/
//! `approved` studies of active projects are eligible for manual rebuilds or recovery scans.
//! Superseded/rejected variants, archived projects and missing domain references whose reference
//! was intentionally removed are never resurrected. A referenced preview/screenshot/asset whose
//! metadata or blob is missing, soft-deleted, purged or corrupt is rebuildable from the original
//! render plan snapshot while source/adapter/config remain available; this service only reads
//! artifact blobs and never deletes blobs outside the artifact store's canonical root.

mod handlers;
pub(crate) mod live_proxy;
pub(crate) mod rebuild;
pub(crate) mod serving;

use axum::Router;

use crate::AppState;

use atrium_contracts::preview::{
    LivePreviewContract, PREVIEW_LIVE_ENABLED_ENV, PREVIEW_ORIGIN_ENV, PreviewDeliveryMode,
    is_valid_preview_origin,
};

/// Resolved preview serving configuration (live preview disabled and no dedicated origin by
/// default).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PreviewConfig {
    /// Optional configured dedicated preview origin (validated bare `http(s)://host[:port]`).
    pub preview_origin: Option<String>,
    /// Optional live preview host flag (defaults to false).
    pub live_preview_enabled: bool,
}

impl PreviewConfig {
    /// Loads preview config from a lookup function without panicking or failing closed-open.
    ///
    /// Invalid origins are ignored (default API-origin sandboxed-iframe mode); invalid booleans
    /// keep the live preview flag disabled.
    #[must_use]
    pub fn from_lookup<F>(lookup: F) -> Self
    where
        F: Fn(&str) -> Option<String>,
    {
        let preview_origin = lookup(PREVIEW_ORIGIN_ENV)
            .map(|value| value.trim().to_owned())
            .filter(|value| is_valid_preview_origin(value));
        let live_preview_enabled = lookup(PREVIEW_LIVE_ENABLED_ENV).is_some_and(|value| {
            matches!(value.trim().to_ascii_lowercase().as_str(), "1" | "true")
        });
        Self {
            preview_origin,
            live_preview_enabled,
        }
    }

    /// Loads preview config from the process environment.
    #[must_use]
    pub fn from_env() -> Self {
        Self::from_lookup(|name| std::env::var(name).ok())
    }

    /// Chosen preview delivery mode for descriptors.
    #[must_use]
    pub fn delivery(&self) -> PreviewDeliveryMode {
        if self.preview_origin.is_some() {
            PreviewDeliveryMode::DedicatedPreviewOrigin
        } else {
            PreviewDeliveryMode::SandboxedIframeApiOrigin
        }
    }

    /// Live preview contract for descriptors (disabled unless explicitly enabled with an origin).
    #[must_use]
    pub fn live_contract(&self) -> LivePreviewContract {
        match (&self.live_preview_enabled, &self.preview_origin) {
            (true, Some(origin)) => LivePreviewContract::enabled_with_origin(origin.clone()),
            _ => LivePreviewContract::disabled(),
        }
    }

    /// True only when the live preview flag is enabled and a dedicated origin is configured.
    #[must_use]
    pub fn live_preview_available(&self) -> bool {
        self.live_preview_enabled && self.preview_origin.is_some()
    }
}

/// Returns the preview router merged by [`crate::build_router`].
pub fn router() -> Router<AppState> {
    handlers::router()
}

pub use serving::{build_preview_csp_metadata, preview_header_contract};
