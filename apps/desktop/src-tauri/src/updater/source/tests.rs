use super::*;
use crate::updater::PLATFORM_WINDOWS_NSIS;
use serde_json::json;
use std::fs;

const KEY: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../../scripts/desktop-release/tests/fixtures/signed_channel_test_only/test_pubkey.txt"
));
const JSON: &[u8] = include_bytes!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../../scripts/desktop-release/tests/fixtures/signed_channel_test_only/latest.json"
));
const SIG: &[u8] = include_bytes!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../../scripts/desktop-release/tests/fixtures/signed_channel_test_only/latest.json.sig"
));
const PAYLOAD: &[u8] = include_bytes!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../../scripts/desktop-release/tests/fixtures/p6_07_test_only/artifact.bin"
));
const BASE: &str = "https://downloads.ibolya.cz/atrium/stable/";
const ENDPOINT: &str = "https://updates.ibolya.cz/atrium/stable/latest.json";
const STABLE: UpdateChannel = UpdateChannel::Stable;

const WINDOWS: DesktopTarget = DesktopTarget::WindowsNsis;
const LINUX: DesktopTarget = DesktopTarget::LinuxElf;

#[cfg(all(any(windows, target_os = "linux"), target_arch = "x86_64"))]
#[path = "../../../tests/support/desktop_update.rs"]
mod desktop;

fn config() -> Value {
    let conf: Value = serde_json::from_str(include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tauri.conf.json"
    )))
    .unwrap();
    let mut config = conf["plugins"]["updater"].clone();
    config["pubkey"] = json!(KEY);
    config["endpoints"] = json!([ENDPOINT]);
    config
}

#[test]
fn release_requires_a_single_safe_endpoint_and_the_matching_compiled_channel() {
    let cfg = config();
    let source = Source::from_config(&cfg, STABLE, Some(BASE), WINDOWS).unwrap();
    assert_eq!(source.endpoint.as_str(), ENDPOINT);
    assert_eq!(source.base.as_str(), BASE);
    assert_eq!(
        Source::from_config(&cfg, STABLE, None, WINDOWS).err(),
        Some(Reject::Unconfigured)
    );
    assert_eq!(
        Source::from_config(&cfg, UpdateChannel::Dev, Some(BASE), WINDOWS).err(),
        Some(Reject::InsecureEndpoint)
    );
    for (name, value) in [
        ("endpoints", json!([ENDPOINT, ENDPOINT])),
        ("endpoints", json!([])),
        ("requireSignedVersion", json!(false)),
        ("allowDowngrades", json!(true)),
        ("dangerousInsecureTransportProtocol", json!(true)),
        ("dangerousAcceptInvalidCerts", json!(true)),
        ("dangerousAcceptInvalidHostnames", json!(true)),
        ("pubkey", json!("")),
    ] {
        let mut bad = cfg.clone();
        bad[name] = value;
        assert!(
            Source::from_config(&bad, STABLE, Some(BASE), WINDOWS).is_err(),
            "{name}"
        );
    }
    for bad in [
        "https://downloads.ibolya.cz/atrium/dev/",
        "https://downloads.ibolya.cz/dev/stable/",
        "https://downloads.ibolya.cz/%64ev/stable/",
        "https://downloads.ibolya.cz/atrium/stable/?test",
        "https://downloads.ibolya.cz/atrium/stable/#test",
        "http://downloads.ibolya.cz/atrium/stable/",
        "https://user@downloads.ibolya.cz/atrium/stable/",
    ] {
        assert_eq!(
            Source::from_config(&cfg, STABLE, Some(bad), WINDOWS).err(),
            Some(Reject::InsecureEndpoint)
        );
    }
}

#[test]
fn linux_and_windows_reject_each_others_paths_manifests_and_mixed_targets() {
    let linux_base = BASE.replace("/stable/", "/linux-x86_64/stable/");
    let base = linux_base.as_str();
    let mut cfg = config();
    assert!(Source::from_config(&cfg, STABLE, Some(base), LINUX).is_err());
    cfg["endpoints"] = json!([format!("{base}latest.json")]);
    assert!(Source::from_config(&cfg, STABLE, Some(BASE), LINUX).is_err());
    assert!(Source::from_config(&cfg, STABLE, Some(BASE), WINDOWS).is_err());
    let source = Source::from_config(&cfg, STABLE, Some(base), LINUX).unwrap();
    assert_eq!(
        authenticate(JSON, SIG, STABLE, &source.base, KEY, LINUX),
        Err(Reject::UnknownPlatform)
    );
    let mut manifest: ChannelManifest = serde_json::from_slice(JSON).unwrap();
    let mut platform = manifest.platforms.remove(WINDOWS.key()).unwrap();
    let valid = format!("{base}Atrium_0.2.0_linux-x86_64.bin");
    for bad in [
        format!("{base}Atrium_0.2.0_x64-setup.exe"),
        valid.replace("0.2.0", "0.2.1"),
        valid.replace("downloads", "other"),
        valid.replace("linux-x86_64/", ""),
        format!("{valid}?v=1"),
    ] {
        platform.url = bad;
        manifest
            .platforms
            .insert(LINUX.key().into(), platform.clone());
        assert_eq!(
            installer_url(&manifest, STABLE, &source.base, LINUX),
            Err(Reject::InsecureEndpoint)
        );
    }
    platform.url = valid.clone();
    manifest
        .platforms
        .insert(LINUX.key().into(), platform.clone());
    assert_eq!(
        installer_url(&manifest, STABLE, &source.base, LINUX)
            .unwrap()
            .as_str(),
        valid
    );
    assert_eq!(
        installer_url(&manifest, STABLE, &source.base, WINDOWS),
        Err(Reject::UnknownPlatform)
    );
    manifest.platforms.insert(WINDOWS.key().into(), platform);
    assert_eq!(
        installer_url(&manifest, STABLE, &source.base, LINUX),
        Err(Reject::ManifestInvalid)
    );
}

#[test]
fn offline_linux_check_rejects_relabelled_payloads_and_short_commit_pins() {
    use crate::updater::{verify_channel_manifest, ChannelUpdateExpectation};

    let mut manifest: ChannelManifest = serde_json::from_slice(JSON).unwrap();
    let platform = manifest.platforms.remove(WINDOWS.key()).unwrap();
    manifest.platforms.insert(LINUX.key().to_owned(), platform);
    let commit = manifest.commit.clone();
    let inspect = |release: &ChannelManifest, pin: &str| {
        verify_channel_manifest(
            &serde_json::to_string(release).unwrap(),
            &ChannelUpdateExpectation {
                channel: STABLE,
                current_version: "0.1.0",
                expected_version: Some("0.2.0"),
                expected_commit: Some(pin),
                target: LINUX.key(),
            },
            KEY,
            PAYLOAD,
        )
    };
    assert_eq!(inspect(&manifest, &commit), Err(Reject::InsecureEndpoint));
    manifest.platforms.get_mut(LINUX.key()).unwrap().url = format!(
        "{}linux-x86_64/stable/{}",
        BASE.strip_suffix("stable/").unwrap(),
        LINUX.filename(&manifest.version)
    );
    assert_eq!(
        inspect(&manifest, &commit[..7]),
        Err(Reject::CommitMismatch)
    );
    assert_eq!(inspect(&manifest, &commit), Err(Reject::UnknownPlatform));
}

#[test]
fn signed_manifest_pins_the_exact_notes_bytes_channel_origin_and_artifact() {
    let base = Url::parse(BASE).unwrap();
    let release = authenticate(JSON, SIG, STABLE, &base, KEY, WINDOWS).unwrap();
    let platform = &release.platforms[PLATFORM_WINDOWS_NSIS];
    assert_eq!(
        verify_payload(platform, KEY, "0.2.0", PAYLOAD).unwrap(),
        platform.sha256
    );
    assert_eq!(
        verify_payload(platform, KEY, "0.2.0", b"changed"),
        Err(Reject::HashMismatch)
    );
    assert_eq!(
        authenticate(JSON, SIG, UpdateChannel::Dev, &base, KEY, WINDOWS),
        Err(Reject::ChannelNotAllowed)
    );
    let other = Url::parse("https://other.invalid/atrium/stable/").unwrap();
    assert_eq!(
        authenticate(JSON, SIG, STABLE, &other, KEY, WINDOWS),
        Err(Reject::InsecureEndpoint)
    );
    assert_eq!(
        authenticate(JSON, b"", STABLE, &base, KEY, WINDOWS),
        Err(Reject::Unsigned)
    );
    assert_eq!(
        authenticate(
            JSON,
            platform.signature.as_bytes(),
            STABLE,
            &base,
            KEY,
            WINDOWS
        ),
        Err(Reject::SignatureInvalid)
    );
    let mut modified = JSON.to_vec();
    modified.push(b'\n');
    assert_eq!(
        authenticate(&modified, SIG, STABLE, &base, KEY, WINDOWS),
        Err(Reject::SignatureInvalid)
    );
    for (field, value) in [
        ("notes", "altered"),
        ("channel", "dev"),
        ("commit", "1234567"),
        ("version", "1.0.0"),
    ] {
        let mut object: Value = serde_json::from_slice(JSON).unwrap();
        object[field] = json!(value);
        assert_eq!(
            authenticate(
                &serde_json::to_vec(&object).unwrap(),
                SIG,
                STABLE,
                &base,
                KEY,
                WINDOWS
            ),
            Err(Reject::SignatureInvalid),
            "{field}"
        );
    }
}

#[test]
fn release_job_checks_the_staged_installer_and_detached_signatures_against_the_release_sha() {
    let release: ChannelManifest = serde_json::from_slice(JSON).unwrap();
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("target")
        .join(uuid::Uuid::new_v4().to_string());
    fs::create_dir_all(&dir).unwrap();
    let file = dir.join("Atrium_0.2.0_x64-setup.exe");
    let sig = dir.join("Atrium_0.2.0_x64-setup.exe.sig");
    fs::write(&file, PAYLOAD).unwrap();
    fs::write(&sig, &release.platforms[PLATFORM_WINDOWS_NSIS].signature).unwrap();
    fs::write(dir.join("latest.json"), JSON).unwrap();
    fs::write(dir.join("latest.json.sig"), SIG).unwrap();
    let verify =
        |version, sha| verify_staged_release(&dir, STABLE, version, sha, BASE, KEY, WINDOWS);
    assert_eq!(verify("0.2.0", &release.commit), Ok(()));
    assert_eq!(
        verify("0.2.0", &release.commit[..7]),
        Err(Reject::CommitMismatch)
    );
    assert_eq!(
        verify("0.2.1", &release.commit),
        Err(Reject::VersionMismatch)
    );
    fs::write(&file, b"wrong artifact").unwrap();
    assert_eq!(verify("0.2.0", &release.commit), Err(Reject::HashMismatch));
    fs::write(&file, PAYLOAD).unwrap();
    fs::write(sig, SIG).unwrap();
    assert_eq!(
        verify("0.2.0", &release.commit),
        Err(Reject::SignatureInvalid)
    );
    fs::remove_dir_all(dir).unwrap();
}
