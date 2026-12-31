//! `atrium://` deep link validation.
//!
//! Supported grammar (all values validated, unknown query parameters rejected):
//! - `atrium://<window>` where `<window>` is `hub`, `studio`, `capture` or `brief`
//! - `atrium://open?window=<window>[&project_id=<uuid>&study_id=<uuid>&task_id=<uuid>&run_id=<uuid>&round_id=<uuid>&brief_id=<uuid>&brief_revision=<n>&node_id=<id>&screen=<id>&variant_id=<uuid>&selected_node_ids=<id,id>&selected_sketch_id=<id>]`
//! - `atrium://open/<window>` (equivalent to the query form)
//!
//! Deep links never carry credentials or tokens and never auto-authenticate. A link only opens or
//! focuses a window and (optionally) forwards resource ids that the UI resolves through normal
//! authenticated, visibility-checked API reads. Malicious URLs (`file:`, `javascript:`, unknown
//! schemes/hosts/actions, credentials, ports, fragments, overlong input) are rejected.

use serde::Serialize;
use url::Url;

use crate::windows::WindowLabel;

/// Maximum deep link length accepted from the OS command line.
///
/// Must be large enough to round-trip any persisted Brief origin selection accepted by the
/// server/contracts: up to 32 selected node ids (64 ASCII characters each) plus a 64-character
/// sketch id, with percent-encoded comma separators and the full Brief/study/variant reference set
/// (~2.7 KiB worst case). 4 KiB keeps bounded input while guaranteeing reopenability.
pub const MAX_DEEP_LINK_LEN: usize = 4096;

/// Validated deep link action.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct DeepLinkAction {
    /// Target window label.
    pub window: WindowLabel,
    /// Optional task reference (UUID string, validated).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub task_id: Option<String>,
    /// Optional run reference (UUID string, validated).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub run_id: Option<String>,
    /// Optional round reference (UUID string, validated).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub round_id: Option<String>,
    /// Optional project reference (UUID string, validated).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub project_id: Option<String>,
    /// Optional design study reference (UUID string, validated) for Studio study deep links.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub study_id: Option<String>,
    /// Optional Brief document reference (UUID string, validated).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub brief_id: Option<String>,
    /// Optional pinned Brief revision (positive integer).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub brief_revision: Option<u64>,
    /// Optional Brief node/step identifier (bounded safe token).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub node_id: Option<String>,
    /// Optional origin screen identifier (bounded safe token).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub screen: Option<String>,
    /// Optional selected design variant reference (UUID string, validated).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub variant_id: Option<String>,
    /// Optional persisted original Brief selection node ids (bounded safe tokens).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub selected_node_ids: Option<Vec<String>>,
    /// Optional persisted original Brief sketch id (bounded safe token).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub selected_sketch_id: Option<String>,
}

/// Parses and validates an `atrium://` deep link.
pub fn parse_deep_link(raw: &str) -> Result<DeepLinkAction, &'static str> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.len() > MAX_DEEP_LINK_LEN {
        return Err("invalid_deep_link");
    }
    if trimmed
        .chars()
        .any(|ch| ch.is_control() || ch.is_whitespace())
    {
        return Err("invalid_deep_link");
    }
    let url = Url::parse(trimmed).map_err(|_| "invalid_deep_link")?;
    if url.scheme() != "atrium" {
        return Err("invalid_scheme");
    }
    if !url.username().is_empty() || url.password().is_some() {
        return Err("invalid_deep_link");
    }
    if url.port().is_some() {
        return Err("invalid_deep_link");
    }
    if url.fragment().is_some() {
        return Err("invalid_deep_link");
    }
    let host = url.host_str().ok_or("invalid_deep_link")?;
    let path_segments: Vec<&str> = url
        .path_segments()
        .map(|segments| segments.filter(|segment| !segment.is_empty()).collect())
        .unwrap_or_default();
    let window_from_host = parse_window(host);
    let (window, action_ok) = if let Some(window) = window_from_host {
        if !path_segments.is_empty() {
            return Err("invalid_deep_link");
        }
        (window, true)
    } else if host == "open" {
        let query_window = query_value(&url, "window")?;
        let path_window = match path_segments.as_slice() {
            [] => None,
            [segment] => Some(parse_window(segment).ok_or("invalid_window")?),
            _ => return Err("invalid_deep_link"),
        };
        let resolved = match (query_window, path_window) {
            (Some(raw), Some(from_path)) => {
                let parsed = parse_window(&raw).ok_or("invalid_window")?;
                if parsed != from_path {
                    return Err("invalid_deep_link");
                }
                parsed
            }
            (Some(raw), None) => parse_window(&raw).ok_or("invalid_window")?,
            (None, Some(from_path)) => from_path,
            (None, None) => return Err("invalid_window"),
        };
        (resolved, true)
    } else {
        return Err("invalid_window");
    };
    if !action_ok {
        return Err("invalid_deep_link");
    }

    let mut task_id = None;
    let mut run_id = None;
    let mut round_id = None;
    let mut project_id = None;
    let mut study_id = None;
    let mut brief_id = None;
    let mut brief_revision = None;
    let mut node_id = None;
    let mut screen = None;
    let mut variant_id = None;
    let mut selected_node_ids = None;
    let mut selected_sketch_id = None;
    let pair_count = url.query_pairs().count();
    for (index, (key, value)) in url.query_pairs().enumerate() {
        let _ = index;
        match key.as_ref() {
            "window" => {
                // Already validated above; for host-form windows a window query must agree.
                if window_from_host.is_some() {
                    let parsed = parse_window(&value).ok_or("invalid_window")?;
                    if parsed != window {
                        return Err("invalid_deep_link");
                    }
                }
            }
            "task_id" => {
                if task_id.is_some() {
                    return Err("invalid_deep_link");
                }
                task_id = Some(validate_uuid(&value)?);
            }
            "run_id" => {
                if run_id.is_some() {
                    return Err("invalid_deep_link");
                }
                run_id = Some(validate_uuid(&value)?);
            }
            "round_id" => {
                if round_id.is_some() {
                    return Err("invalid_deep_link");
                }
                round_id = Some(validate_uuid(&value)?);
            }
            "project_id" => {
                if project_id.is_some() {
                    return Err("invalid_deep_link");
                }
                project_id = Some(validate_uuid(&value)?);
            }
            "study_id" => {
                if study_id.is_some() {
                    return Err("invalid_deep_link");
                }
                study_id = Some(validate_uuid(&value)?);
            }
            "brief_id" => {
                if brief_id.is_some() {
                    return Err("invalid_deep_link");
                }
                brief_id = Some(validate_uuid(&value)?);
            }
            "variant_id" => {
                if variant_id.is_some() {
                    return Err("invalid_deep_link");
                }
                variant_id = Some(validate_uuid(&value)?);
            }
            "brief_revision" => {
                if brief_revision.is_some() {
                    return Err("invalid_deep_link");
                }
                let parsed = value.parse::<u64>().map_err(|_| "invalid_reference")?;
                if parsed == 0 {
                    return Err("invalid_reference");
                }
                brief_revision = Some(parsed);
            }
            "node_id" => {
                if node_id.is_some() {
                    return Err("invalid_deep_link");
                }
                node_id = Some(validate_token(&value, true, false)?);
            }
            "screen" => {
                if screen.is_some() {
                    return Err("invalid_deep_link");
                }
                screen = Some(validate_token(&value, true, true)?);
            }
            "selected_node_ids" => {
                if selected_node_ids.is_some() {
                    return Err("invalid_deep_link");
                }
                let parts = value.split(',').collect::<Vec<_>>();
                if parts.is_empty() || parts.len() > 32 {
                    return Err("invalid_reference");
                }
                let mut ids = Vec::with_capacity(parts.len());
                for part in parts {
                    let id = validate_token(part, true, false)?;
                    if !ids.contains(&id) {
                        ids.push(id);
                    }
                }
                selected_node_ids = Some(ids);
            }
            "selected_sketch_id" => {
                if selected_sketch_id.is_some() {
                    return Err("invalid_deep_link");
                }
                selected_sketch_id = Some(validate_token(&value, true, false)?);
            }
            _ => return Err("invalid_deep_link"),
        }
    }
    if pair_count > 13 {
        return Err("invalid_deep_link");
    }
    Ok(DeepLinkAction {
        window,
        task_id,
        run_id,
        round_id,
        project_id,
        study_id,
        brief_id,
        brief_revision,
        node_id,
        screen,
        variant_id,
        selected_node_ids,
        selected_sketch_id,
    })
}

fn query_value(url: &Url, expected_key: &str) -> Result<Option<String>, &'static str> {
    let mut found: Option<String> = None;
    for (key, value) in url.query_pairs() {
        if key == expected_key {
            if found.is_some() {
                return Err("invalid_deep_link");
            }
            found = Some(value.into_owned());
        }
    }
    Ok(found)
}

fn parse_window(raw: &str) -> Option<WindowLabel> {
    match raw {
        "hub" => Some(WindowLabel::Hub),
        "studio" | "design" => Some(WindowLabel::Studio),
        "capture" => Some(WindowLabel::Capture),
        "brief" => Some(WindowLabel::Brief),
        _ => None,
    }
}

fn validate_uuid(raw: &str) -> Result<String, &'static str> {
    let parsed = uuid::Uuid::parse_str(raw).map_err(|_| "invalid_reference")?;
    Ok(parsed.hyphenated().to_string())
}

fn validate_token(raw: &str, allow_dot: bool, allow_colon: bool) -> Result<String, &'static str> {
    if raw.is_empty() || raw.len() > 64 || !raw.is_ascii() {
        return Err("invalid_reference");
    }
    let valid = raw.bytes().all(|byte| {
        byte.is_ascii_alphanumeric()
            || matches!(byte, b'_' | b'-')
            || (allow_dot && byte == b'.')
            || (allow_colon && byte == b':')
    });
    if !valid {
        return Err("invalid_reference");
    }
    Ok(raw.to_owned())
}

/// Returns the first valid `atrium://` deep link found in command-line arguments. Invalid links
/// are ignored (callers never log raw argument values, preventing token-bearing URLs leaking).
pub fn deep_link_from_args<I, S>(args: I) -> Option<DeepLinkAction>
where
    I: IntoIterator<Item = S>,
    S: AsRef<str>,
{
    for arg in args {
        let value = arg.as_ref();
        if value.starts_with("atrium://") {
            if let Ok(action) = parse_deep_link(value) {
                return Some(action);
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn uuid(n: u128) -> String {
        uuid::Uuid::from_u128(n).hyphenated().to_string()
    }

    #[test]
    fn parses_open_actions_for_allowed_windows() {
        let action = parse_deep_link("atrium://open?window=studio").unwrap();
        assert_eq!(action.window, WindowLabel::Studio);
        assert!(action.task_id.is_none());

        let capture = parse_deep_link("atrium://capture").unwrap();
        assert_eq!(capture.window, WindowLabel::Capture);
        let design = parse_deep_link("atrium://open/design").unwrap();
        assert_eq!(design.window, WindowLabel::Studio);

        let task_id = uuid(7);
        let action = parse_deep_link(&format!(
            "atrium://open?window=hub&task_id={task_id}&run_id={}&round_id={}",
            uuid(8),
            uuid(9)
        ))
        .unwrap();
        assert_eq!(action.window, WindowLabel::Hub);
        assert_eq!(action.task_id.as_deref(), Some(task_id.as_str()));
        assert!(action.run_id.is_some());
        assert!(action.round_id.is_some());
        assert!(action.project_id.is_none());

        let host_form = parse_deep_link(&format!("atrium://hub?project_id={}", uuid(10))).unwrap();
        assert_eq!(host_form.window, WindowLabel::Hub);
        assert_eq!(host_form.project_id.as_deref(), Some(uuid(10).as_str()));

        let study = parse_deep_link(&format!(
            "atrium://open?window=studio&project_id={}&study_id={}",
            uuid(11),
            uuid(12)
        ))
        .unwrap();
        assert_eq!(study.window, WindowLabel::Studio);
        assert_eq!(study.study_id.as_deref(), Some(uuid(12).as_str()));

        let brief_step = parse_deep_link(&format!(
            "atrium://open?window=brief&project_id={}&brief_id={}&brief_revision=3&node_id=step-a&screen=brief_editor&study_id={}&variant_id={}&selected_node_ids=step-a,sketch-node&selected_sketch_id=sketch-1",
            uuid(13),
            uuid(14),
            uuid(15),
            uuid(16)
        ))
        .unwrap();
        assert_eq!(brief_step.window, WindowLabel::Brief);
        assert_eq!(brief_step.brief_id.as_deref(), Some(uuid(14).as_str()));
        assert_eq!(brief_step.brief_revision, Some(3));
        assert_eq!(brief_step.node_id.as_deref(), Some("step-a"));
        assert_eq!(brief_step.screen.as_deref(), Some("brief_editor"));
        assert_eq!(brief_step.study_id.as_deref(), Some(uuid(15).as_str()));
        assert_eq!(brief_step.variant_id.as_deref(), Some(uuid(16).as_str()));
        assert_eq!(
            brief_step.selected_node_ids,
            Some(vec!["step-a".to_owned(), "sketch-node".to_owned()])
        );
        assert_eq!(brief_step.selected_sketch_id.as_deref(), Some("sketch-1"));
    }

    #[test]
    fn rejects_malicious_and_unknown_links() {
        let bad = [
            "",
            "not a url",
            "file:///C:/Windows/System32/calc.exe",
            "javascript:alert(1)",
            "http://example.test/open?window=hub",
            "atrium://",
            "atrium://unknown",
            "atrium://open",
            "atrium://open?window=evil",
            "atrium://open?window=studio&window=hub",
            "atrium://open/hub/extra",
            "atrium://open?window=studio&task_id=not-a-uuid",
            "atrium://open?window=studio&task_id=../../etc",
            "atrium://open?window=studio&study_id=not-a-uuid",
            "atrium://open?window=brief&brief_revision=0",
            "atrium://open?window=brief&node_id=bad%20node",
            "atrium://open?window=brief&screen=../escape",
            "atrium://open?window=brief&selected_node_ids=step-a,bad%20node",
            "atrium://open?window=brief&selected_node_ids=",
            "atrium://open?window=brief&selected_sketch_id=../escape",
            "atrium://open?window=studio&token=abc",
            "atrium://user:pass@open?window=hub",
            "atrium://open:8080?window=hub",
            "atrium://open?window=hub#frag",
            "atrium://open?window=hub&task_id=550e8400-e29b-41d4-a716-446655440000&task_id=550e8400-e29b-41d4-a716-446655440001",
            "atrium://open?window=hub%0Ainjected",
        ];
        for raw in bad {
            assert!(
                parse_deep_link(raw).is_err(),
                "expected deep link {raw:?} to be rejected"
            );
        }
        let long = format!(
            "atrium://open?window=hub&task_id={}",
            "a".repeat(MAX_DEEP_LINK_LEN)
        );
        assert!(parse_deep_link(&long).is_err());
    }

    #[test]
    fn accepts_every_persisted_brief_selection_extreme_through_native_path() {
        // Mirrors the largest selection accepted by `CreateBriefDesignStudyRequest`: 32 node ids
        // and one sketch id of the full 64-character bound, encoded like the desktop
        // `URLSearchParams` builder (commas as `%2C`, colon as `%3A`).
        let node_ids: Vec<String> = (0..32)
            .map(|index| format!("{index:02}.a_{}", "n".repeat(59)))
            .collect();
        assert!(node_ids.iter().all(|id| id.len() == 64));
        let sketch_id = format!("s._{}", "k".repeat(61));
        assert_eq!(sketch_id.len(), 64);
        let encoded_ids = node_ids.join("%2C");
        let raw = format!(
            "atrium://open?window=brief&project_id={}&brief_id={}&brief_revision=42&node_id={}&screen=brief%3Aeditor&study_id={}&variant_id={}&selected_node_ids={encoded_ids}&selected_sketch_id={sketch_id}",
            uuid(21),
            uuid(22),
            node_ids[0],
            uuid(23),
            uuid(24),
        );
        assert!(
            raw.len() > 2048,
            "regression link must exceed the old 2 KiB bound (got {})",
            raw.len()
        );
        assert!(raw.len() <= MAX_DEEP_LINK_LEN);
        let action = parse_deep_link(&raw).expect("accepted persisted selection must parse");
        assert_eq!(action.window, WindowLabel::Brief);
        assert_eq!(action.node_id.as_deref(), Some(node_ids[0].as_str()));
        assert_eq!(action.screen.as_deref(), Some("brief:editor"));
        assert_eq!(
            action.selected_node_ids.as_deref(),
            Some(node_ids.as_slice())
        );
        assert_eq!(
            action.selected_sketch_id.as_deref(),
            Some(sketch_id.as_str())
        );

        // Worst-case URL encoding: a 64-character screen made entirely of colons (encoded as
        // `%3A` by the desktop builder) and the largest signed 64-bit Brief revision still fit
        // inside the native bound alongside the full selection.
        let colon_screen = ":".repeat(64);
        let encoded_screen = "%3A".repeat(64);
        let widest = format!(
            "atrium://open?window=brief&project_id={}&brief_id={}&brief_revision=9223372036854775807&node_id={}&screen={encoded_screen}&study_id={}&variant_id={}&selected_node_ids={encoded_ids}&selected_sketch_id={sketch_id}",
            uuid(21),
            uuid(22),
            node_ids[0],
            uuid(23),
            uuid(24),
        );
        assert!(widest.len() > raw.len());
        assert!(widest.len() <= MAX_DEEP_LINK_LEN);
        let action = parse_deep_link(&widest).expect("widest persisted selection must parse");
        assert_eq!(action.screen.as_deref(), Some(colon_screen.as_str()));
        assert_eq!(action.brief_revision, Some(i64::MAX as u64));
        assert_eq!(
            action.selected_node_ids.as_deref(),
            Some(node_ids.as_slice())
        );

        // A single valid 64-char sketch-only selection also reopens.
        let sketch_only = format!("atrium://open?window=brief&selected_sketch_id={sketch_id}");
        let action = parse_deep_link(&sketch_only).expect("sketch-only selection parses");
        assert!(action.selected_node_ids.is_none());
        assert_eq!(
            action.selected_sketch_id.as_deref(),
            Some(sketch_id.as_str())
        );

        // Duplicate persisted ids (accepted by validation) collapse without rejecting the link.
        let duplicates = format!(
            "atrium://open?window=brief&selected_node_ids={}%2C{}",
            node_ids[0], node_ids[0]
        );
        let action = parse_deep_link(&duplicates).expect("duplicates parse");
        assert_eq!(action.selected_node_ids, Some(vec![node_ids[0].clone()]));
    }

    #[test]
    fn extracts_only_valid_links_from_arguments() {
        let args = [
            "atrium-desktop.exe",
            "--flag",
            "atrium://open?window=evil",
            "atrium://open?window=capture",
        ];
        let action = deep_link_from_args(args).unwrap();
        assert_eq!(action.window, WindowLabel::Capture);
        assert!(deep_link_from_args(["app.exe", "--second-instance"]).is_none());
    }
}
