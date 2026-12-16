//! `atrium://` deep link validation.
//!
//! Supported grammar (all values validated, unknown query parameters rejected):
//! - `atrium://<window>` where `<window>` is `hub`, `studio`, `capture` or `brief`
//! - `atrium://open?window=<window>[&project_id=<uuid>&task_id=<uuid>&run_id=<uuid>&round_id=<uuid>]`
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
pub const MAX_DEEP_LINK_LEN: usize = 2048;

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
            _ => return Err("invalid_deep_link"),
        }
    }
    if pair_count > 5 {
        return Err("invalid_deep_link");
    }
    Ok(DeepLinkAction {
        window,
        task_id,
        run_id,
        round_id,
        project_id,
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
        let long = format!("atrium://open?window=hub&task_id={}", "a".repeat(4000));
        assert!(parse_deep_link(&long).is_err());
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
