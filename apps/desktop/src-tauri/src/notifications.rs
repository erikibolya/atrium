//! Desktop notification and tray-badge bridge (P6-02).
//!
//! The WebView never passes free-form notification content: it maps server notification kinds to
//! bounded generic summaries in the UI layer (no task titles, comments, secrets or payloads), and
//! this module validates/redacts again before asking the OS notification plugin to display them.
//! Permission is checked through the plugin; if denied/unavailable the UI falls back to the
//! in-app notification center and toast. Quiet/mute/quiet-hours and dedupe live in the UI store.

use std::sync::Mutex;

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager, State};
use tauri_plugin_notification::NotificationExt;

/// Maximum OS notification title length (characters).
pub const MAX_TITLE_CHARS: usize = 120;
/// Maximum OS notification body length (characters).
pub const MAX_BODY_CHARS: usize = 240;
/// Maximum badge count accepted from the UI.
pub const MAX_BADGE_COUNT: u32 = 9999;

/// Generic, bounded OS notification request from the WebView.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NotificationRequest {
    /// Generic title from the EN/CS catalog.
    pub title: String,
    /// Generic body from the EN/CS catalog (never server payload text).
    pub body: String,
}

/// Validated notification content ready for OS display.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BoundedNotification {
    /// Sanitized title.
    pub title: String,
    /// Sanitized body.
    pub body: String,
}

/// Notification validation failure (value-free, never echoes content).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NotificationError {
    /// Stable code.
    pub code: &'static str,
    /// Generic message.
    pub message: &'static str,
}

impl NotificationError {
    const fn new(code: &'static str, message: &'static str) -> Self {
        Self { code, message }
    }
}

fn contains_secret_marker(value: &str) -> bool {
    let lower = value.to_ascii_lowercase();
    [
        "atr_pat_",
        "atr_agt_",
        "authorization",
        "set-cookie",
        "x-csrf-token",
        "bearer ",
        "password=",
        "token=",
    ]
    .iter()
    .any(|marker| lower.contains(marker))
}

fn normalize_whitespace(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    let mut previous_space = false;
    for ch in value.chars() {
        if ch.is_control() || ch.is_whitespace() {
            if !previous_space && !out.is_empty() {
                out.push(' ');
            }
            previous_space = true;
        } else {
            out.push(ch);
            previous_space = false;
        }
    }
    out.trim().to_owned()
}

fn truncate_chars(value: &str, max_chars: usize) -> String {
    let mut chars = value.chars();
    let collected: String = chars.by_ref().take(max_chars).collect();
    collected
}

/// Validates and bounds a notification request. Rejects token-like secret markers instead of
/// silently displaying them.
pub fn sanitize_notification(
    request: &NotificationRequest,
) -> Result<BoundedNotification, NotificationError> {
    if contains_secret_marker(&request.title) || contains_secret_marker(&request.body) {
        return Err(NotificationError::new(
            "secret_payload_rejected",
            "Notification content was rejected.",
        ));
    }
    let title = normalize_whitespace(&request.title);
    if title.is_empty() {
        return Err(NotificationError::new(
            "invalid_notification",
            "Notification title is required.",
        ));
    }
    let title = truncate_chars(&title, MAX_TITLE_CHARS);
    let body = normalize_whitespace(&request.body);
    let body = truncate_chars(&body, MAX_BODY_CHARS);
    Ok(BoundedNotification { title, body })
}

/// Tray badge counts from the shared server snapshot (never invented client-side).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct TrayBadge {
    /// Unread notification count.
    pub unread: u32,
    /// Needs-attention task count.
    pub needs_attention: u32,
}

impl TrayBadge {
    /// Creates a clamped badge state.
    #[must_use]
    pub const fn clamped(unread: u32, needs_attention: u32) -> Self {
        Self {
            unread: if unread > MAX_BADGE_COUNT {
                MAX_BADGE_COUNT
            } else {
                unread
            },
            needs_attention: if needs_attention > MAX_BADGE_COUNT {
                MAX_BADGE_COUNT
            } else {
                needs_attention
            },
        }
    }
}

/// Tray tooltip derived from the shared snapshot counts.
#[must_use]
pub fn tray_tooltip(badge: TrayBadge) -> String {
    match (badge.unread, badge.needs_attention) {
        (0, 0) => "Atrium".to_owned(),
        (unread, 0) => format!("Atrium — {unread} unread"),
        (0, attention) => format!("Atrium — {attention} needing attention"),
        (unread, attention) => {
            format!("Atrium — {unread} unread · {attention} needing attention")
        }
    }
}

/// Tray menu item label for the needs-attention entry.
#[must_use]
pub fn tray_attention_label(count: u32) -> String {
    if count == 0 {
        "Needs attention (0)".to_owned()
    } else {
        format!("Needs attention ({count})")
    }
}

/// Managed tray badge state.
#[derive(Debug, Default)]
pub struct TrayBadgeState(pub Mutex<TrayBadge>);

impl TrayBadgeState {
    /// Reads a copy of the current counts.
    #[must_use]
    pub fn snapshot(&self) -> TrayBadge {
        self.0.lock().map(|guard| *guard).unwrap_or_default()
    }
}

/// Applies badge counts to the tray tooltip/menu and stores them. Counts are clamped and never
/// include notification content.
pub fn apply_tray_badge(app: &AppHandle, badge: TrayBadge) -> TrayBadge {
    let badge = TrayBadge::clamped(badge.unread, badge.needs_attention);
    if let Some(state) = app.try_state::<TrayBadgeState>() {
        if let Ok(mut guard) = state.0.lock() {
            *guard = badge;
        }
    }
    crate::tray::update_tray_badge(app, badge);
    badge
}

/// Returns the OS notification permission as a stable string.
#[must_use]
pub fn permission_state_label(permission: tauri::plugin::PermissionState) -> &'static str {
    match permission {
        tauri::plugin::PermissionState::Granted => "granted",
        tauri::plugin::PermissionState::Denied => "denied",
        _ => "prompt",
    }
}

/// Tauri command: query OS notification permission state.
#[tauri::command]
pub fn notification_permission(app: AppHandle) -> String {
    match app.notification().permission_state() {
        Ok(state) => permission_state_label(state).to_owned(),
        Err(_) => "unavailable".to_owned(),
    }
}

/// Tauri command: show a bounded generic OS notification.
#[tauri::command]
pub fn notification_show(
    app: AppHandle,
    request: NotificationRequest,
) -> Result<BoundedNotification, crate::api::ApiErrorPayload> {
    let bounded = sanitize_notification(&request)
        .map_err(|error| crate::api::ApiErrorPayload::new(error.code, error.message))?;
    app.notification()
        .builder()
        .title(bounded.title.clone())
        .body(bounded.body.clone())
        .show()
        .map_err(|_| {
            crate::api::ApiErrorPayload::new(
                "notification_failed",
                "The notification could not be shown.",
            )
        })?;
    Ok(bounded)
}

/// Tauri command: update tray badge counts/tooltip from the shared server snapshot.
#[tauri::command]
pub fn tray_set_badge(
    app: AppHandle,
    state: State<'_, TrayBadgeState>,
    unread: u32,
    needs_attention: u32,
) -> TrayBadge {
    let badge = TrayBadge::clamped(unread, needs_attention);
    if let Ok(mut guard) = state.0.lock() {
        *guard = badge;
    }
    crate::tray::update_tray_badge(&app, badge);
    badge
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn notifications_are_normalized_and_bounded() {
        let bounded = sanitize_notification(&NotificationRequest {
            title: "  Review\nready  ".to_owned(),
            body: "A task needs your review.".to_owned(),
        })
        .unwrap();
        assert_eq!(bounded.title, "Review ready");
        assert_eq!(bounded.body, "A task needs your review.");

        let long = sanitize_notification(&NotificationRequest {
            title: "T".repeat(500),
            body: "B".repeat(500),
        })
        .unwrap();
        assert_eq!(long.title.chars().count(), MAX_TITLE_CHARS);
        assert_eq!(long.body.chars().count(), MAX_BODY_CHARS);

        let unicode = sanitize_notification(&NotificationRequest {
            title: "Připraveno k recenzi".to_owned(),
            body: "Úkol čeká na vaši kontrolu.".to_owned(),
        })
        .unwrap();
        assert_eq!(unicode.title, "Připraveno k recenzi");
        assert!(sanitize_notification(&NotificationRequest {
            title: " \n\t ".to_owned(),
            body: "x".to_owned(),
        })
        .is_err());
    }

    #[test]
    fn secret_markers_are_rejected_without_echoing_content() {
        let error = sanitize_notification(&NotificationRequest {
            title: "Token leaked".to_owned(),
            body: "atr_pat_TEST_0123456789abcdef".to_owned(),
        })
        .unwrap_err();
        assert_eq!(error.code, "secret_payload_rejected");
        assert!(!error.message.contains("atr_pat_"));
        assert!(sanitize_notification(&NotificationRequest {
            title: "Authorization: Bearer x".to_owned(),
            body: String::new(),
        })
        .is_err());
        assert!(sanitize_notification(&NotificationRequest {
            title: "Agent".to_owned(),
            body: "atr_agt_TEST_token".to_owned(),
        })
        .is_err());
    }

    #[test]
    fn tray_badge_is_clamped_and_tooltip_is_stable() {
        let badge = TrayBadge::clamped(3, 2);
        assert_eq!(badge.unread, 3);
        assert_eq!(badge.needs_attention, 2);
        assert_eq!(
            tray_tooltip(badge),
            "Atrium — 3 unread · 2 needing attention"
        );
        assert_eq!(tray_tooltip(TrayBadge::clamped(0, 0)), "Atrium");
        assert_eq!(tray_tooltip(TrayBadge::clamped(1, 0)), "Atrium — 1 unread");
        assert_eq!(
            tray_tooltip(TrayBadge::clamped(0, 4)),
            "Atrium — 4 needing attention"
        );
        assert_eq!(
            TrayBadge::clamped(u32::MAX, 100_000).unread,
            MAX_BADGE_COUNT
        );
        assert_eq!(
            TrayBadge::clamped(0, u32::MAX).needs_attention,
            MAX_BADGE_COUNT
        );
        assert_eq!(tray_attention_label(0), "Needs attention (0)");
        assert_eq!(tray_attention_label(7), "Needs attention (7)");
        let state = TrayBadgeState::default();
        assert_eq!(state.snapshot(), TrayBadge::default());
    }

    #[test]
    fn permission_labels_are_stable() {
        assert_eq!(
            permission_state_label(tauri::plugin::PermissionState::Granted),
            "granted"
        );
        assert_eq!(
            permission_state_label(tauri::plugin::PermissionState::Denied),
            "denied"
        );
        assert_eq!(
            permission_state_label(tauri::plugin::PermissionState::Prompt),
            "prompt"
        );
    }
}
