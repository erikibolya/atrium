//! P6-07 version/build info, bundle/NSIS/updater configuration, security and tooling tests.
//! No network access.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use atrium_desktop_lib::updater::{updater_status_from_raw, UpdateChannel};
use atrium_desktop_lib::version::{
    build_channel, build_commit, build_commit_label, format_build_commit, version_info,
    version_view, BuildChannel, DESKTOP_VERSION, SERVICE_NAME,
};
use serde_json::Value;

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../..")
        .canonicalize()
        .expect("repo root")
}

fn tauri_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn read_json(path: &Path) -> Value {
    let raw = std::fs::read_to_string(path)
        .unwrap_or_else(|error| panic!("read {}: {error}", path.display()));
    serde_json::from_str(&raw).unwrap_or_else(|error| panic!("parse {}: {error}", path.display()))
}

fn parse_cargo_package_version(cargo_toml: &str) -> Option<String> {
    let mut in_package = false;
    for raw_line in cargo_toml.lines() {
        let line = raw_line.trim();
        if line.starts_with('[') {
            in_package = line == "[package]";
            continue;
        }
        if !in_package {
            continue;
        }
        if let Some(rest) = line.strip_prefix("version") {
            let rest = rest.trim_start();
            if let Some(rest) = rest.strip_prefix('=') {
                let value = rest.trim().trim_matches('"');
                if !value.is_empty() {
                    return Some(value.to_owned());
                }
            }
        }
    }
    None
}

#[test]
fn version_metadata_is_consistent_across_package_cargo_and_tauri_conf() {
    let root = repo_root();
    let package: Value = read_json(&root.join("apps/desktop/package.json"));
    let tauri: Value = read_json(&tauri_dir().join("tauri.conf.json"));
    let cargo = std::fs::read_to_string(tauri_dir().join("Cargo.toml")).expect("read Cargo.toml");
    let package_version = package["version"].as_str().expect("package version");
    let cargo_version = parse_cargo_package_version(&cargo).expect("Cargo package version");
    let tauri_version = tauri["version"].as_str().expect("tauri version");
    assert_eq!(package_version, cargo_version);
    assert_eq!(package_version, tauri_version);
    assert_eq!(package_version, env!("CARGO_PKG_VERSION"));
    assert_eq!(package_version, DESKTOP_VERSION);
}

#[test]
fn version_view_is_read_only_honest_and_aligned_with_ops_model() {
    let view = version_info();
    assert_eq!(view.service, SERVICE_NAME);
    assert_eq!(view.service, "atrium-desktop");
    assert_eq!(view.version, env!("CARGO_PKG_VERSION"));
    assert_eq!(view.channel, build_channel());
    assert_eq!(view.build_commit, build_commit());
    assert_eq!(
        view.build_commit,
        format_build_commit(option_env!("ATRIUM_BUILD_COMMIT"))
    );
    assert_eq!(version_view(), view);
    if view.build_commit.is_none() {
        assert_eq!(view.build_commit_label, "unknown");
        let json = serde_json::to_value(&view).expect("serialize version view");
        assert!(json.get("build_commit").is_none());
        assert_eq!(json["build_commit_label"], "unknown");
    }
    assert_eq!(build_commit_label(None), "unknown");
    assert_eq!(format_build_commit(Some("  ")), None);
    assert_eq!(
        format_build_commit(Some("abc1234")).as_deref(),
        Some("abc1234")
    );
    assert_eq!(BuildChannel::parse("dev"), Some(BuildChannel::Dev));
    assert_eq!(BuildChannel::parse("stable"), Some(BuildChannel::Stable));
    assert_eq!(BuildChannel::parse("other"), None);

    // Build metadata injection hooks are present in build.rs.
    let build_rs = std::fs::read_to_string(tauri_dir().join("build.rs")).expect("read build.rs");
    assert!(build_rs.contains("rerun-if-env-changed=ATRIUM_BUILD_COMMIT"));
    assert!(build_rs.contains("rerun-if-env-changed=ATRIUM_BUILD_CHANNEL"));
}

#[test]
fn tauri_bundle_identifier_csp_windows_and_nsis_config_are_locked_down() {
    let conf = read_json(&tauri_dir().join("tauri.conf.json"));
    assert_eq!(conf["productName"], "Atrium");
    assert_eq!(conf["identifier"], "dev.erikibolya.atrium");
    assert_eq!(conf["version"], DESKTOP_VERSION);
    assert_eq!(conf["app"]["withGlobalTauri"], false);
    let csp = conf["app"]["security"]["csp"]
        .as_str()
        .expect("non-null CSP string");
    for directive in [
        "default-src 'self'",
        "script-src 'self'",
        "connect-src 'self' ipc: http://ipc.localhost",
    ] {
        assert!(csp.contains(directive), "CSP missing {directive}");
    }
    assert!(!csp.contains("unsafe-eval"));
    assert!(!csp.contains('*'));
    let hub = conf["app"]["windows"]
        .as_array()
        .expect("windows")
        .iter()
        .find(|window| window["label"] == "hub")
        .expect("hub window preserved");
    assert_eq!(hub["visible"], false);
    assert_eq!(hub["title"], "Atrium");
    assert_eq!(hub["width"], 1360);
    assert_eq!(hub["height"], 860);

    let bundle = &conf["bundle"];
    assert_eq!(bundle["active"], true);
    assert_eq!(bundle["targets"], serde_json::json!(["nsis"]));
    assert_eq!(bundle["createUpdaterArtifacts"], true);
    assert_eq!(bundle["license"], "MIT");
    assert_eq!(bundle["publisher"], "Erik Ibolya");
    let windows = &bundle["windows"];
    assert_eq!(
        windows["webviewInstallMode"]["type"],
        "downloadBootstrapper"
    );
    assert_eq!(windows["allowDowngrades"], false);
    let nsis = &windows["nsis"];
    assert_eq!(nsis["installMode"], "currentUser");
    assert_eq!(nsis["languages"], serde_json::json!(["English", "Czech"]));
    assert_eq!(nsis["displayLanguageSelector"], false);
    assert_eq!(nsis["installerIcon"], "icons/icon.ico");
    assert!(nsis.get("installerHooks").is_none(), "no custom NSIS hooks");

    let icons = bundle["icon"].as_array().expect("icon list");
    let names: BTreeSet<&str> = icons.iter().filter_map(Value::as_str).collect();
    for required in [
        "icons/32x32.png",
        "icons/128x128.png",
        "icons/128x128@2x.png",
        "icons/icon.ico",
        "icons/icon.png",
    ] {
        assert!(names.contains(required), "missing icon {required}");
        let path = tauri_dir().join(required);
        assert!(path.exists(), "icon file missing: {required}");
        validate_icon(&path, required);
    }
}

fn validate_icon(path: &Path, relative: &str) {
    let bytes = std::fs::read(path).expect("read icon");
    assert!(bytes.len() > 24, "truncated icon {relative}");
    if relative.ends_with(".png") {
        assert_eq!(&bytes[..8], b"\x89PNG\r\n\x1a\n", "PNG magic {relative}");
        assert_eq!(&bytes[12..16], b"IHDR", "PNG IHDR {relative}");
        let width = u32::from_be_bytes(bytes[16..20].try_into().expect("width"));
        let height = u32::from_be_bytes(bytes[20..24].try_into().expect("height"));
        let expected = match relative {
            "icons/32x32.png" => (32, 32),
            "icons/128x128.png" => (128, 128),
            "icons/128x128@2x.png" => (256, 256),
            "icons/icon.png" => (512, 512),
            _ => (width.max(1), height.max(1)),
        };
        assert_eq!((width, height), expected, "icon dimensions {relative}");
    } else if relative.ends_with(".ico") {
        assert_eq!(u16::from_le_bytes([bytes[0], bytes[1]]), 0);
        assert_eq!(u16::from_le_bytes([bytes[2], bytes[3]]), 1);
        let count = u16::from_le_bytes([bytes[4], bytes[5]]);
        assert!(count >= 1, "ICO entries {relative}");
    }
}

#[test]
fn updater_config_is_fail_closed_and_contains_no_private_or_fake_production_key() {
    let conf = read_json(&tauri_dir().join("tauri.conf.json"));
    let updater = &conf["plugins"]["updater"];
    assert_eq!(updater["pubkey"], "");
    assert_eq!(updater["endpoints"], serde_json::json!([]));
    assert_eq!(updater["windows"]["installMode"], "passive");
    assert_eq!(updater["dangerousInsecureTransportProtocol"], false);
    assert_eq!(updater["dangerousAcceptInvalidCerts"], false);
    assert_eq!(updater["dangerousAcceptInvalidHostnames"], false);
    assert_eq!(updater["requireSignedVersion"], true);
    assert_eq!(updater["allowDowngrades"], false);
    let status = updater_status_from_raw(updater);
    assert!(!status.configured);
    assert_eq!(status.status, "updater_not_configured");
    assert_eq!(status.current_version, DESKTOP_VERSION);
    assert_eq!(status.channel, build_channel().as_str());
    // The plugin's config deserializer accepts the shipped base config (app startup).
    let parsed: tauri_plugin_updater::Config =
        serde_json::from_value(updater.clone()).expect("updater plugin config deserializes");
    assert_eq!(parsed.pubkey, "");
    assert!(parsed.endpoints.is_empty());
    assert!(parsed.require_signed_version);
    assert!(!parsed.allow_downgrades);
    assert!(format!("{:?}", parsed.windows).contains("Passive"));
}

#[test]
fn release_overlay_config_parses_and_reports_configured() {
    let conf = read_json(&tauri_dir().join("tauri.conf.json"));
    let base_updater = conf["plugins"]["updater"].clone();
    let test_only_pubkey = std::fs::read_to_string(
        repo_root().join("scripts/desktop-release/tests/fixtures/p6_07_test_only/test_pubkey.txt"),
    )
    .expect("read test-only pubkey")
    .trim()
    .to_owned();
    let mut overlay = base_updater;
    overlay["pubkey"] = Value::String(test_only_pubkey.clone());
    overlay["endpoints"] =
        serde_json::json!(["https://updates.ibolya.cz/atrium/stable/latest.json"]);
    let parsed: tauri_plugin_updater::Config =
        serde_json::from_value(overlay.clone()).expect("release overlay config parses");
    assert_eq!(parsed.pubkey, test_only_pubkey);
    assert_eq!(parsed.endpoints.len(), 1);
    assert!(parsed.require_signed_version);
    assert!(!parsed.allow_downgrades);
    assert!(!parsed.dangerous_insecure_transport_protocol);
    assert!(format!("{:?}", parsed.windows).contains("Passive"));
    let status = updater_status_from_raw(&overlay);
    assert!(status.configured);
    assert_eq!(status.status, "updater_configured");
}

#[test]
fn capabilities_keep_one_window_each_and_core_default_only() {
    for label in ["hub", "studio", "capture", "brief"] {
        let cap = read_json(&tauri_dir().join(format!("capabilities/{label}.json")));
        assert_eq!(cap["windows"], serde_json::json!([label]));
        assert_eq!(cap["permissions"], serde_json::json!(["core:default"]));
    }
}

#[test]
fn channel_templates_and_manifest_schema_are_separate_and_placeholders() {
    let root = repo_root();
    let channels = read_json(&root.join("scripts/desktop-release/channels.json"));
    assert_eq!(channels["schema_version"], 1);
    assert_eq!(channels["platform"], "windows-x86_64-nsis");
    let dev = channels["channels"]["dev"]["endpoint"]
        .as_str()
        .expect("dev endpoint");
    let stable = channels["channels"]["stable"]["endpoint"]
        .as_str()
        .expect("stable endpoint");
    assert_ne!(dev, stable);
    assert!(dev.starts_with("https://"));
    assert!(stable.starts_with("https://"));
    assert!(dev.ends_with("/atrium/dev/latest.json"));
    assert!(stable.ends_with("/atrium/stable/latest.json"));
    assert!(dev.contains(".example/"));
    assert!(stable.contains(".example/"));
    assert_eq!(UpdateChannel::Dev.manifest_path(), "dev/latest.json");
    assert_eq!(UpdateChannel::Stable.manifest_path(), "stable/latest.json");

    let schema = read_json(&root.join("scripts/desktop-release/channel-manifest.schema.json"));
    assert_eq!(
        schema["$schema"],
        "https://json-schema.org/draft/2020-12/schema"
    );
    assert_eq!(
        schema["properties"]["channel"]["enum"],
        serde_json::json!(["dev", "stable"])
    );
    assert_eq!(schema["properties"]["schema_version"]["const"], 1);
    let required: BTreeSet<&str> = schema["required"]
        .as_array()
        .expect("required")
        .iter()
        .filter_map(Value::as_str)
        .collect();
    for field in [
        "schema_version",
        "channel",
        "version",
        "commit",
        "pub_date",
        "notes",
        "platforms",
    ] {
        assert!(required.contains(field), "schema missing required {field}");
    }
    let platform_required: BTreeSet<&str> = schema["$defs"]["platform"]["required"]
        .as_array()
        .expect("platform required")
        .iter()
        .filter_map(Value::as_str)
        .collect();
    for field in ["url", "signature", "sha256", "size_bytes"] {
        assert!(platform_required.contains(field));
    }
}

#[test]
fn release_workflow_is_manual_least_privilege_pinned_and_never_pushes() {
    let workflow =
        std::fs::read_to_string(repo_root().join(".github/workflows/desktop-release.yml"))
            .expect("read release workflow")
            .replace("\r\n", "\n");
    assert!(workflow.contains("workflow_dispatch:"));
    for line in workflow.lines() {
        let trimmed = line.trim();
        assert!(
            !trimmed.starts_with("pull_request:") && !trimmed.starts_with("pull_request_target:"),
            "release workflow must not trigger on pull requests"
        );
        assert!(
            !trimmed.starts_with("push:"),
            "release workflow must not trigger on push"
        );
    }
    assert!(workflow.contains("permissions:\n  contents: read"));
    assert!(!workflow.contains("git push"));
    assert!(!workflow.contains("git tag "));
    assert!(!workflow.contains("gh release create"));
    assert!(
        workflow.contains("TAURI_SIGNING_PRIVATE_KEY: ${{ secrets.TAURI_SIGNING_PRIVATE_KEY }}")
    );
    assert!(workflow.contains("environment: desktop-release"));
    assert_eq!(
        workflow
            .matches("npm run build --prefix packages/annotations")
            .count(),
        2,
        "both clean Windows builds need the local annotations package"
    );
    assert!(workflow.contains("--example verify_desktop_release"));
    assert!(
        !workflow.contains("--clobber"),
        "never overwrite a published installer"
    );
    assert!(workflow.contains("github.repository"));
    let mut uses_count = 0;
    for line in workflow.lines() {
        let trimmed = line.trim();
        if !trimmed.starts_with("- name:") && !trimmed.starts_with("uses:") {
            continue;
        }
        if let Some(uses) = trimmed.strip_prefix("uses:") {
            uses_count += 1;
            let reference = uses.split_whitespace().next().unwrap_or_default();
            let (_, sha) = reference.rsplit_once('@').expect("pinned action @sha");
            assert_eq!(
                sha.len(),
                40,
                "action must use full commit SHA: {reference}"
            );
            assert!(sha.chars().all(|ch| ch.is_ascii_hexdigit()));
        }
    }
    assert!(uses_count >= 6, "expected pinned actions in workflow");
}

#[test]
fn release_tooling_contains_no_private_keys_or_secret_material() {
    let root = repo_root();
    let raw_marker = format!("{} {} {} {}", "rsign", "encrypted", "secret", "key");
    let comment_marker = format!("untrusted comment: {raw_marker}");
    let encoded_marker = base64_prefix(&comment_marker);
    let mut scanned = 0usize;
    for dir in ["scripts/desktop-release", "docs/release"] {
        let base = root.join(dir);
        if !base.exists() {
            continue;
        }
        scan_tree(&base, &raw_marker, &encoded_marker, &mut scanned);
    }
    assert!(scanned >= 5, "expected release files to scan");
    let fixture_dir = root.join("scripts/desktop-release/tests/fixtures/p6_07_test_only");
    let readme = std::fs::read_to_string(fixture_dir.join("README.md")).expect("fixture README");
    assert!(readme.contains("NOT production"));
    assert!(readme.contains("private key"));
}

fn base64_prefix(text: &str) -> String {
    // Minimal standard base64 encoder for marker scanning (no extra test dependency).
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let bytes = text.as_bytes();
    let mut out = String::new();
    let mut index = 0;
    while index + 3 <= bytes.len() && out.len() < 48 {
        let chunk = ((bytes[index] as u32) << 16)
            | ((bytes[index + 1] as u32) << 8)
            | (bytes[index + 2] as u32);
        out.push(TABLE[((chunk >> 18) & 63) as usize] as char);
        out.push(TABLE[((chunk >> 12) & 63) as usize] as char);
        out.push(TABLE[((chunk >> 6) & 63) as usize] as char);
        out.push(TABLE[(chunk & 63) as usize] as char);
        index += 3;
    }
    out.truncate(48);
    out
}

fn scan_tree(dir: &Path, raw_marker: &str, encoded_marker: &str, scanned: &mut usize) {
    for entry in std::fs::read_dir(dir).expect("read release dir") {
        let entry = entry.expect("dir entry");
        let path = entry.path();
        if path.is_dir() {
            scan_tree(&path, raw_marker, encoded_marker, scanned);
            continue;
        }
        let name = path
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or_default();
        assert!(
            !(name.ends_with(".key") || name.ends_with(".pem") || name.ends_with(".pfx")),
            "private key-like file must not be committed: {}",
            path.display()
        );
        let text = std::fs::read_to_string(&path).unwrap_or_default();
        assert!(
            !text.contains(raw_marker) && !text.contains(encoded_marker),
            "private key material marker found in {}",
            path.display()
        );
        *scanned += 1;
    }
}
