use super::*;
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

#[cfg(all(windows, target_arch = "x86_64"))]
#[path = "../../../tests/support/desktop_update.rs"]
mod windows;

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
    let source = Source::from_config(&cfg, STABLE, Some(BASE)).unwrap();
    assert_eq!(source.endpoint.as_str(), ENDPOINT);
    assert_eq!(source.base.as_str(), BASE);
    assert_eq!(
        Source::from_config(&cfg, STABLE, None).err(),
        Some(Reject::Unconfigured)
    );
    assert_eq!(
        Source::from_config(&cfg, UpdateChannel::Dev, Some(BASE)).err(),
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
            Source::from_config(&bad, STABLE, Some(BASE)).is_err(),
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
            Source::from_config(&cfg, STABLE, Some(bad)).err(),
            Some(Reject::InsecureEndpoint)
        );
    }
}

#[test]
fn signed_manifest_pins_the_exact_notes_bytes_channel_origin_and_artifact() {
    let base = Url::parse(BASE).unwrap();
    let release = authenticate(JSON, SIG, STABLE, &base, KEY).unwrap();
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
        authenticate(JSON, SIG, UpdateChannel::Dev, &base, KEY),
        Err(Reject::ChannelNotAllowed)
    );
    let other = Url::parse("https://other.invalid/atrium/stable/").unwrap();
    assert_eq!(
        authenticate(JSON, SIG, STABLE, &other, KEY),
        Err(Reject::InsecureEndpoint)
    );
    assert_eq!(
        authenticate(JSON, b"", STABLE, &base, KEY),
        Err(Reject::Unsigned)
    );
    assert_eq!(
        authenticate(JSON, platform.signature.as_bytes(), STABLE, &base, KEY),
        Err(Reject::SignatureInvalid)
    );
    let mut modified = JSON.to_vec();
    modified.push(b'\n');
    assert_eq!(
        authenticate(&modified, SIG, STABLE, &base, KEY),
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
                KEY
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
    let verify = |version, sha| verify_staged_release(&dir, STABLE, version, sha, BASE, KEY);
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
