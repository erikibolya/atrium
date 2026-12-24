//! P6-07 offline updater verification tests (no network).
//!
//! Uses the clearly non-production test-only minisign fixture under
//! `scripts/desktop-release/tests/fixtures/p6_07_test_only/` (throwaway keypair, private key
//! discarded before commit). Verifies valid test-signed manifests are accepted and unsigned,
//! malformed, tampered, wrong-hash, wrong-commit, wrong-channel, wrong-version, unknown-platform
//! and insecure-endpoint updates are rejected.

use std::path::PathBuf;

use atrium_desktop_lib::updater::{
    sha256_hex, verify_channel_manifest, verify_minisign_signature, verify_update_artifact_bytes,
    verify_update_offer, ChannelUpdateExpectation, UpdateChannel, UpdateOffer, UpdateRejection,
    PLATFORM_WINDOWS_NSIS,
};
use base64::Engine as _;
use serde_json::{json, Value};

const TEST_URL: &str = "https://downloads.ibolya.cz/atrium/stable/Atrium_0.2.0_x64-setup.exe";
const TEST_COMMIT: &str = "0123456789abcdef0123456789abcdef01234567";
const UNVERSIONED_OTHER_KEY_RAW: &str =
    "untrusted comment: minisign public key E7620F1842B4E81F\nRWQf6LRCGA9i53mlYecO4IzT51TGPpvWucNSCh1CBM0QTaLn73Y7GFO3";

fn fixture_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../../scripts/desktop-release/tests/fixtures/p6_07_test_only")
}

fn fixture_bytes(name: &str) -> Vec<u8> {
    std::fs::read(fixture_dir().join(name)).expect("read P6-07 test-only fixture")
}

fn fixture_text(name: &str) -> String {
    String::from_utf8(fixture_bytes(name))
        .expect("utf8 fixture")
        .trim()
        .to_owned()
}

fn manifest_json(
    channel: &str,
    version: &str,
    commit: &str,
    signature: &str,
    sha256: &str,
    size_bytes: u64,
    url: &str,
) -> String {
    json!({
        "schema_version": 1,
        "channel": channel,
        "version": version,
        "commit": commit,
        "pub_date": "2026-12-16T00:00:00Z",
        "notes": "test-only fixture release",
        "platforms": {
            PLATFORM_WINDOWS_NSIS: {
                "url": url,
                "signature": signature,
                "sha256": sha256,
                "size_bytes": size_bytes
            }
        }
    })
    .to_string()
}

fn valid_manifest_std() -> (String, Vec<u8>, String) {
    let artifact = fixture_bytes("artifact.bin");
    let signature = fixture_text("artifact.bin.sig");
    let sha = sha256_hex(&artifact);
    let manifest = manifest_json(
        "stable",
        "0.2.0",
        TEST_COMMIT,
        &signature,
        &sha,
        artifact.len() as u64,
        TEST_URL,
    );
    (manifest, artifact, fixture_text("test_pubkey.txt"))
}

fn expectation<'a>(channel: UpdateChannel) -> ChannelUpdateExpectation<'a> {
    ChannelUpdateExpectation {
        channel,
        current_version: "0.1.0",
        expected_version: Some("0.2.0"),
        expected_commit: Some(TEST_COMMIT),
        target: PLATFORM_WINDOWS_NSIS,
    }
}

#[test]
fn valid_test_signed_manifest_is_accepted_for_its_channel() {
    let (manifest, artifact, pubkey) = valid_manifest_std();
    let verified = verify_channel_manifest(
        &manifest,
        &expectation(UpdateChannel::Stable),
        &pubkey,
        &artifact,
    )
    .expect("valid test-signed manifest accepted");
    assert_eq!(verified.channel, UpdateChannel::Stable);
    assert_eq!(verified.version, "0.2.0");
    assert_eq!(verified.commit, TEST_COMMIT);
    assert_eq!(verified.sha256, sha256_hex(&artifact));
    assert_eq!(verified.url, TEST_URL);
    assert_eq!(verified.target, PLATFORM_WINDOWS_NSIS);

    // Same artifact signed over channel=dev is valid only for the dev channel.
    let dev_manifest = manifest_json(
        "dev",
        "0.2.0",
        TEST_COMMIT,
        &fixture_text("artifact.bin.sig"),
        &sha256_hex(&artifact),
        artifact.len() as u64,
        TEST_URL,
    );
    let verified_dev = verify_channel_manifest(
        &dev_manifest,
        &expectation(UpdateChannel::Dev),
        &pubkey,
        &artifact,
    )
    .expect("valid dev manifest accepted for dev channel");
    assert_eq!(verified_dev.channel, UpdateChannel::Dev);

    // Signature verification helper also binds the signed version in the trusted comment.
    verify_minisign_signature(
        &pubkey,
        &fixture_text("artifact.bin.sig"),
        &artifact,
        Some("0.2.0"),
    )
    .expect("test-only signature verifies");
    assert_eq!(
        verify_minisign_signature(
            &pubkey,
            &fixture_text("artifact.bin.sig"),
            &artifact,
            Some("0.3.0")
        ),
        Err(UpdateRejection::SignatureInvalid)
    );
}

#[test]
fn unsigned_malformed_and_wrong_key_signatures_are_rejected() {
    let (manifest, artifact, pubkey) = valid_manifest_std();

    // Empty signature is unsigned.
    let unsigned = manifest_json(
        "stable",
        "0.2.0",
        TEST_COMMIT,
        "",
        &sha256_hex(&artifact),
        artifact.len() as u64,
        TEST_URL,
    );
    assert_eq!(
        verify_channel_manifest(
            &unsigned,
            &expectation(UpdateChannel::Stable),
            &pubkey,
            &artifact
        ),
        Err(UpdateRejection::Unsigned)
    );

    // Malformed base64 signature.
    let malformed = manifest_json(
        "stable",
        "0.2.0",
        TEST_COMMIT,
        "not-base64-at-all",
        &sha256_hex(&artifact),
        artifact.len() as u64,
        TEST_URL,
    );
    assert_eq!(
        verify_channel_manifest(
            &malformed,
            &expectation(UpdateChannel::Stable),
            &pubkey,
            &artifact
        ),
        Err(UpdateRejection::SignatureInvalid)
    );

    // Valid base64 UTF-8 that is not a minisign signature.
    let garbage =
        base64::engine::general_purpose::STANDARD.encode("untrusted comment: not minisign");
    let malformed_manifest = manifest_json(
        "stable",
        "0.2.0",
        TEST_COMMIT,
        &garbage,
        &sha256_hex(&artifact),
        artifact.len() as u64,
        TEST_URL,
    );
    assert_eq!(
        verify_channel_manifest(
            &malformed_manifest,
            &expectation(UpdateChannel::Stable),
            &pubkey,
            &artifact
        ),
        Err(UpdateRejection::SignatureInvalid)
    );

    // Tampered signature content (valid base64 shape, invalid cryptography).
    let mut tampered_signature = fixture_text("artifact.bin.sig");
    let index = tampered_signature
        .char_indices()
        .skip(90)
        .find(|(_, ch)| ch.is_ascii_alphanumeric())
        .map(|(index, _)| index)
        .expect("signature payload char");
    let replacement = if tampered_signature.as_bytes()[index] == b'A' {
        'B'
    } else {
        'A'
    };
    tampered_signature.replace_range(index..index + 1, &replacement.to_string());
    let tampered_sig_manifest = manifest_json(
        "stable",
        "0.2.0",
        TEST_COMMIT,
        &tampered_signature,
        &sha256_hex(&artifact),
        artifact.len() as u64,
        TEST_URL,
    );
    assert_eq!(
        verify_channel_manifest(
            &tampered_sig_manifest,
            &expectation(UpdateChannel::Stable),
            &pubkey,
            &artifact
        ),
        Err(UpdateRejection::SignatureInvalid)
    );

    // Different valid minisign key (public test vector) rejects the signature.
    let other_key = base64::engine::general_purpose::STANDARD.encode(UNVERSIONED_OTHER_KEY_RAW);
    assert_eq!(
        verify_channel_manifest(
            &manifest,
            &expectation(UpdateChannel::Stable),
            &other_key,
            &artifact
        ),
        Err(UpdateRejection::SignatureInvalid)
    );

    // Missing/invalid configured pubkey fails closed.
    for bad_key in ["", "not-a-key"] {
        assert_eq!(
            verify_channel_manifest(
                &manifest,
                &expectation(UpdateChannel::Stable),
                bad_key,
                &artifact
            ),
            Err(UpdateRejection::Unconfigured)
        );
    }
}

#[test]
fn tampered_artifact_wrong_hash_and_wrong_size_are_rejected() {
    let (manifest, artifact, pubkey) = valid_manifest_std();
    let mut tampered_artifact = artifact.clone();
    tampered_artifact[0] ^= 0x01;
    assert_eq!(
        verify_channel_manifest(
            &manifest,
            &expectation(UpdateChannel::Stable),
            &pubkey,
            &tampered_artifact
        ),
        Err(UpdateRejection::HashMismatch)
    );
    assert_eq!(
        verify_channel_manifest(
            &manifest,
            &expectation(UpdateChannel::Stable),
            &pubkey,
            b"short"
        ),
        Err(UpdateRejection::HashMismatch)
    );

    let wrong_hash = manifest_json(
        "stable",
        "0.2.0",
        TEST_COMMIT,
        &fixture_text("artifact.bin.sig"),
        &"a".repeat(64),
        artifact.len() as u64,
        TEST_URL,
    );
    assert_eq!(
        verify_channel_manifest(
            &wrong_hash,
            &expectation(UpdateChannel::Stable),
            &pubkey,
            &artifact
        ),
        Err(UpdateRejection::HashMismatch)
    );

    let malformed_hash = manifest_json(
        "stable",
        "0.2.0",
        TEST_COMMIT,
        &fixture_text("artifact.bin.sig"),
        "abc123",
        artifact.len() as u64,
        TEST_URL,
    );
    assert_eq!(
        verify_channel_manifest(
            &malformed_hash,
            &expectation(UpdateChannel::Stable),
            &pubkey,
            &artifact
        ),
        Err(UpdateRejection::InvalidHash)
    );

    let wrong_size = manifest_json(
        "stable",
        "0.2.0",
        TEST_COMMIT,
        &fixture_text("artifact.bin.sig"),
        &sha256_hex(&artifact),
        artifact.len() as u64 + 1,
        TEST_URL,
    );
    assert_eq!(
        verify_channel_manifest(
            &wrong_size,
            &expectation(UpdateChannel::Stable),
            &pubkey,
            &artifact
        ),
        Err(UpdateRejection::HashMismatch)
    );
}

#[test]
fn wrong_commit_missing_expected_commit_and_unknown_platform_are_rejected() {
    let (manifest, artifact, pubkey) = valid_manifest_std();

    let wrong_expected = ChannelUpdateExpectation {
        expected_commit: Some("ffffffffffffffffffffffffffffffffffffffff"),
        ..expectation(UpdateChannel::Stable)
    };
    assert_eq!(
        verify_channel_manifest(&manifest, &wrong_expected, &pubkey, &artifact),
        Err(UpdateRejection::CommitMismatch)
    );
    let missing_expected = ChannelUpdateExpectation {
        expected_commit: None,
        ..expectation(UpdateChannel::Stable)
    };
    assert_eq!(
        verify_channel_manifest(&manifest, &missing_expected, &pubkey, &artifact),
        Err(UpdateRejection::CommitMismatch)
    );
    let empty_expected = ChannelUpdateExpectation {
        expected_commit: Some("   "),
        ..expectation(UpdateChannel::Stable)
    };
    assert_eq!(
        verify_channel_manifest(&manifest, &empty_expected, &pubkey, &artifact),
        Err(UpdateRejection::CommitMismatch)
    );

    // A short expected commit prefix matches the full manifest commit.
    let short_expected = ChannelUpdateExpectation {
        expected_commit: Some("0123456"),
        ..expectation(UpdateChannel::Stable)
    };
    assert!(verify_channel_manifest(&manifest, &short_expected, &pubkey, &artifact).is_ok());

    // The distributed manifest must always identify the full release commit,
    // even if an operator uses a short prefix in the offline inspection tool.
    for bad in [
        &TEST_COMMIT[..7],
        &"0".repeat(40),
        &TEST_COMMIT.to_uppercase(),
    ] {
        let mut object: Value = serde_json::from_str(&manifest).unwrap();
        object["commit"] = json!(bad);
        assert_eq!(
            verify_channel_manifest(
                &object.to_string(),
                &expectation(UpdateChannel::Stable),
                &pubkey,
                &artifact
            ),
            Err(UpdateRejection::CommitMismatch),
            "{bad}"
        );
    }

    let bad_manifest_commit = manifest_json(
        "stable",
        "0.2.0",
        "not-a-commit",
        &fixture_text("artifact.bin.sig"),
        &sha256_hex(&artifact),
        artifact.len() as u64,
        TEST_URL,
    );
    assert_eq!(
        verify_channel_manifest(
            &bad_manifest_commit,
            &expectation(UpdateChannel::Stable),
            &pubkey,
            &artifact
        ),
        Err(UpdateRejection::CommitMismatch)
    );

    let unknown_platform = json!({
        "schema_version": 1,
        "channel": "stable",
        "version": "0.2.0",
        "commit": TEST_COMMIT,
        "pub_date": "2026-12-16T00:00:00Z",
        "notes": "",
        "platforms": {
            "linux-x86_64": {
                "url": TEST_URL,
                "signature": fixture_text("artifact.bin.sig"),
                "sha256": sha256_hex(&artifact),
                "size_bytes": artifact.len() as u64
            }
        }
    })
    .to_string();
    assert_eq!(
        verify_channel_manifest(
            &unknown_platform,
            &expectation(UpdateChannel::Stable),
            &pubkey,
            &artifact
        ),
        Err(UpdateRejection::UnknownPlatform)
    );
}

#[test]
fn signed_version_binds_the_entire_release_identity() {
    let key = fixture_text("test_pubkey.txt");
    let signature = fixture_text("artifact.bin.sig");
    for version in ["0.2.0-beta.1", "0.2.0+other", "0.2.0-"] {
        assert_eq!(
            verify_minisign_signature(
                &key,
                &signature,
                b"atrium-p6-07-test-artifact-v0.2.0\n",
                Some(version),
            ),
            Err(UpdateRejection::SignatureInvalid),
            "{version}"
        );
    }
}

#[test]
fn channel_version_downgrade_and_signed_version_binding_are_enforced() {
    let (manifest, artifact, pubkey) = valid_manifest_std();

    // Stable manifest offered to dev expectation (and vice versa) is channel-mismatched.
    assert_eq!(
        verify_channel_manifest(
            &manifest,
            &expectation(UpdateChannel::Dev),
            &pubkey,
            &artifact
        ),
        Err(UpdateRejection::ChannelNotAllowed)
    );

    // Downgrade/same version rejected.
    let downgrade_expectation = ChannelUpdateExpectation {
        current_version: "0.2.0",
        expected_version: Some("0.2.0"),
        ..expectation(UpdateChannel::Stable)
    };
    assert_eq!(
        verify_channel_manifest(&manifest, &downgrade_expectation, &pubkey, &artifact),
        Err(UpdateRejection::NotNewer)
    );
    let older_expectation = ChannelUpdateExpectation {
        current_version: "0.3.0",
        expected_version: None,
        ..expectation(UpdateChannel::Stable)
    };
    assert_eq!(
        verify_channel_manifest(&manifest, &older_expectation, &pubkey, &artifact),
        Err(UpdateRejection::NotNewer)
    );

    // Explicit expected version mismatch.
    let wrong_version = ChannelUpdateExpectation {
        expected_version: Some("0.3.0"),
        ..expectation(UpdateChannel::Stable)
    };
    assert_eq!(
        verify_channel_manifest(&manifest, &wrong_version, &pubkey, &artifact),
        Err(UpdateRejection::VersionMismatch)
    );

    // Manifest announces a newer version than the signature trusted comment was signed for.
    let swapped_version = manifest_json(
        "stable",
        "0.3.0",
        TEST_COMMIT,
        &fixture_text("artifact.bin.sig"),
        &sha256_hex(&artifact),
        artifact.len() as u64,
        TEST_URL,
    );
    let no_pinned_version = ChannelUpdateExpectation {
        expected_version: None,
        ..expectation(UpdateChannel::Stable)
    };
    assert_eq!(
        verify_channel_manifest(&swapped_version, &no_pinned_version, &pubkey, &artifact),
        Err(UpdateRejection::SignatureInvalid)
    );
}

#[test]
fn malformed_manifest_and_insecure_endpoints_are_rejected() {
    let (manifest, artifact, pubkey) = valid_manifest_std();
    assert_eq!(
        verify_channel_manifest(
            "not json",
            &expectation(UpdateChannel::Stable),
            &pubkey,
            &artifact
        ),
        Err(UpdateRejection::ManifestInvalid)
    );
    let mut value: Value = serde_json::from_str(&manifest).expect("parse fixture manifest");
    value["schema_version"] = json!(2);
    assert_eq!(
        verify_channel_manifest(
            &value.to_string(),
            &expectation(UpdateChannel::Stable),
            &pubkey,
            &artifact
        ),
        Err(UpdateRejection::ManifestInvalid)
    );
    let mut value: Value = serde_json::from_str(&manifest).expect("parse fixture manifest");
    value["unexpected"] = json!(true);
    assert_eq!(
        verify_channel_manifest(
            &value.to_string(),
            &expectation(UpdateChannel::Stable),
            &pubkey,
            &artifact
        ),
        Err(UpdateRejection::ManifestInvalid)
    );
    let mut value: Value = serde_json::from_str(&manifest).expect("parse fixture manifest");
    value["notes"] = json!("n".repeat(20_001));
    assert_eq!(
        verify_channel_manifest(
            &value.to_string(),
            &expectation(UpdateChannel::Stable),
            &pubkey,
            &artifact
        ),
        Err(UpdateRejection::ManifestInvalid)
    );

    for bad_url in [
        "http://downloads.ibolya.cz/atrium/stable/Atrium_0.2.0_x64-setup.exe",
        "https://user:pass@downloads.ibolya.cz/atrium/stable/Atrium_0.2.0_x64-setup.exe",
        "https://downloads.atrium.example/atrium/stable/Atrium_0.2.0_x64-setup.exe",
        "file:///C:/Windows/System32/calc.exe",
    ] {
        let bad_endpoint = manifest_json(
            "stable",
            "0.2.0",
            TEST_COMMIT,
            &fixture_text("artifact.bin.sig"),
            &sha256_hex(&artifact),
            artifact.len() as u64,
            bad_url,
        );
        assert_eq!(
            verify_channel_manifest(
                &bad_endpoint,
                &expectation(UpdateChannel::Stable),
                &pubkey,
                &artifact
            ),
            Err(UpdateRejection::InsecureEndpoint),
            "expected insecure endpoint rejection for {bad_url}"
        );
    }
}

#[test]
fn legacy_offer_guards_check_hash_commit_signature_and_version_without_network() {
    let artifact = fixture_bytes("artifact.bin");
    let signature = fixture_text("artifact.bin.sig");
    let mut offer = UpdateOffer {
        channel: UpdateChannel::Stable,
        current_version: "0.1.0".to_owned(),
        offered_version: "0.2.0".to_owned(),
        current_commit: TEST_COMMIT.to_owned(),
        artifact_commit: TEST_COMMIT.to_owned(),
        expected_sha256: sha256_hex(&artifact),
        signature: signature.clone(),
        signature_verified: true,
    };
    assert_eq!(verify_update_offer(&offer), Ok(()));
    assert_eq!(verify_update_artifact_bytes(&offer, &artifact), Ok(()));
    assert_eq!(
        verify_update_artifact_bytes(&offer, b"tampered"),
        Err(UpdateRejection::HashMismatch)
    );
    offer.signature_verified = false;
    assert_eq!(verify_update_offer(&offer), Err(UpdateRejection::Unsigned));
    offer.signature_verified = true;
    offer.signature.clear();
    assert_eq!(verify_update_offer(&offer), Err(UpdateRejection::Unsigned));
    offer.signature = signature;
    offer.current_commit = "fffffff".to_owned();
    assert_eq!(
        verify_update_offer(&offer),
        Err(UpdateRejection::CommitMismatch)
    );
    assert_eq!(UpdateRejection::HashMismatch.code(), "update_hash_mismatch");
}
