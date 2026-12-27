//! P4-01 pure validation, storage containment, MIME/decoder cap, hash and retention tests.

#![allow(clippy::too_many_lines)]

mod support;

use std::fs;
use std::time::Duration;

use atrium_server::artifacts::{
    ArtifactConfig, ArtifactInspectionError, ArtifactStore, CleanupPolicy,
    DEFAULT_DOCUMENT_MAX_BYTES, DEFAULT_IMAGE_MAX_BYTES, DEFAULT_JSON_MAX_BYTES,
    DEFAULT_PROJECT_QUOTA_BYTES, DEFAULT_TEXT_MAX_BYTES, DEFAULT_VIDEO_MAX_BYTES, StoredBlobCheck,
    StoredBlobProbe, content_sha256, detect_mime, detect_upload_mime, is_active_content_mime,
    is_valid_storage_key, parse_content_hash, sanitize_filename, scan_bytes_for_secrets,
    sha256_hex, storage_key_for, validate_filename, validate_kind, validate_media_constraints,
    validate_sha256_hex, validate_storage_key,
};
use uuid::Uuid;

#[test]
fn filename_rules_reject_traversal_windows_ads_reserved_hidden_and_absolute_names() {
    assert_eq!(
        validate_filename(Some(" screenshot.png ")),
        Ok("screenshot.png".to_owned())
    );
    assert_eq!(
        validate_filename(Some("report 2026-12.pdf")),
        Ok("report 2026-12.pdf".to_owned())
    );
    assert!(validate_filename(None).is_err());
    assert!(validate_filename(Some("")).is_err());
    assert!(validate_filename(Some(&"a".repeat(256))).is_err());
    for name in [
        "../evil.png",
        "..\\evil.png",
        "dir/file.png",
        "dir\\file.png",
        "C:\\Windows\\system.png",
        "/etc/passwd",
        "a:b.png",
        "file.txt:stream",
        "bad\0name.png",
        ".env",
        ".hidden",
        "name.",
        "name .",
        "CON.txt",
        "lpt9.log",
        "COM0.bin",
        "CONIN$.txt",
        "quote\".png",
        "star*.png",
        "pipe|name.png",
        "less<name.png",
        "question?.png",
        "bad\u{0007}name",
    ] {
        assert!(
            validate_filename(Some(name)).is_err(),
            "expected filename rejection for {name:?}"
        );
    }
    assert_eq!(sanitize_filename("../evil name?.png"), "evil name_.png");
    assert_eq!(sanitize_filename("CON.txt"), "artifact_CON.txt");
    assert_eq!(sanitize_filename("..."), "artifact");
    assert_eq!(
        validate_kind(" screenshot_1 "),
        Ok("screenshot_1".to_owned())
    );
    assert!(validate_kind("").is_err());
    assert!(validate_kind("BadKind").is_err());
    assert!(validate_kind(&"k".repeat(65)).is_err());
}

#[test]
fn mime_sniffing_uses_content_magic_and_allowlist_only() {
    assert_eq!(
        detect_upload_mime(b"\x89PNG\r\n\x1a\nrest"),
        Some("image/png")
    );
    assert_eq!(
        detect_upload_mime(&[0xFF, 0xD8, 0xFF, 0xE0]),
        Some("image/jpeg")
    );
    assert_eq!(detect_upload_mime(b"GIF89a..."), Some("image/gif"));
    assert_eq!(detect_upload_mime(b"RIFF1234WEBPVP8 "), Some("image/webp"));
    assert_eq!(
        detect_upload_mime(b"\x00\x00\x00\x18ftypmp42"),
        Some("video/mp4")
    );
    assert_eq!(
        detect_upload_mime(&[0x1A, 0x45, 0xDF, 0xA3, 1, 2]),
        Some("video/webm")
    );
    assert_eq!(detect_upload_mime(b"%PDF-1.7"), Some("application/pdf"));
    assert_eq!(
        detect_upload_mime(br#"{"ok":true}"#),
        Some("application/json")
    );
    assert_eq!(detect_upload_mime(b"hello world\n"), Some("text/plain"));
    assert_eq!(
        detect_upload_mime(b"<!doctype html><html><body>hi</body></html>"),
        Some("text/html")
    );
    assert_eq!(
        detect_upload_mime(b"<html><script>alert(1)</script></html>"),
        Some("text/html")
    );
    assert_eq!(
        detect_upload_mime(b"body { color: red; }"),
        Some("text/css")
    );
    assert_eq!(
        detect_upload_mime(b"<svg xmlns=\"http://www.w3.org/2000/svg\"></svg>"),
        Some("image/svg+xml")
    );
    assert_eq!(
        detect_upload_mime(b"<?xml version=\"1.0\"?><svg></svg>"),
        Some("image/svg+xml")
    );
    // Legacy P2 detector remains bit-compatible for existing callers/tests.
    assert_eq!(
        detect_mime(b"<html><script>alert(1)</script>"),
        Some("text/plain")
    );
    assert_eq!(detect_upload_mime(&[0_u8, 1, 2, 3]), None);
    assert_eq!(detect_upload_mime(b""), None);
    assert!(is_active_content_mime("text/html"));
    assert!(is_active_content_mime("image/svg+xml"));
    assert!(is_active_content_mime("text/css"));
    assert!(!is_active_content_mime("image/png"));
}

#[test]
fn css_child_selectors_are_detected_without_treating_markup_as_css() {
    let css = "main > h1, .card>button { display: block; }";
    assert_eq!(detect_upload_mime(css.as_bytes()), Some("text/css"));
    for (payload, mime) in [
        (format!("<html><style>{css}</style></html>"), "text/html"),
        (format!("<svg><style>{css}</style></svg>"), "image/svg+xml"),
        (format!("{css}<script>alert(1)</script>"), "text/plain"),
        (format!("{css}{}<svg/>", " ".repeat(2048)), "text/plain"),
    ] {
        assert_eq!(detect_upload_mime(payload.as_bytes()), Some(mime));
    }
}

#[test]
fn staged_css_child_selectors_cannot_hide_markup_beyond_the_upload_prefix() {
    let root = std::env::temp_dir().join(format!("atrium-p401-css-{}", Uuid::now_v7()));
    let store = ArtifactStore::new(ArtifactConfig::new(root.clone(), 128 * 1024));
    let css = format!("main > h1 {{ display: block; }}{}", " ".repeat(64 * 1024));
    let mimes = ["", "<html></html>"].map(|suffix| {
        let mut staged = store.stage_upload().unwrap();
        staged.append(css.as_bytes()).unwrap();
        staged.append(suffix.as_bytes()).unwrap();
        staged.finish().unwrap();
        store.inspect_staged(&staged).unwrap().mime
    });
    fs::remove_dir_all(root).unwrap();
    assert_eq!(mimes, ["text/css", "text/plain"]);
}

#[test]
fn hash_format_storage_keys_and_containment_are_strict() {
    assert_eq!(
        sha256_hex(b"abc"),
        "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
    );
    assert_eq!(
        content_sha256(b"abc"),
        "sha256:ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
    );
    let hex = "ab".repeat(32);
    assert!(validate_sha256_hex(&hex).is_ok());
    assert!(validate_sha256_hex(&hex.to_uppercase()).is_err());
    assert!(validate_sha256_hex("short").is_err());
    assert_eq!(
        parse_content_hash(&format!("sha256:{hex}")).unwrap(),
        hex.as_str()
    );
    assert!(parse_content_hash(&hex).is_err());
    let key = storage_key_for(&hex);
    assert_eq!(key, format!("sha256/ab/ab/{hex}"));
    assert!(validate_storage_key(&key).is_ok());
    assert!(is_valid_storage_key(&key));
    for bad in [
        "sha256/ab/cd/".to_owned(),
        "sha256/../x".to_owned(),
        "sha256\\ab\\ab\\x".to_owned(),
        "sha256/AB/ab/ABCD".to_owned(),
        format!("sha256/aa/bb/{hex}"),
        format!("other/ab/ab/{hex}"),
        format!("sha256/ab/ab/{hex}/extra"),
        format!("sha256/ab/ab/{hex}\0"),
    ] {
        assert!(!is_valid_storage_key(&bad), "expected bad key {bad:?}");
    }
}

#[test]
fn config_env_limits_caps_and_retention_policy_are_configurable() {
    let mut config = ArtifactConfig::new(std::env::temp_dir(), 100);
    assert_eq!(config.max_bytes, 100);
    assert_eq!(config.effective_max_bytes("image/png"), 100);
    assert_eq!(config.effective_max_bytes("video/mp4"), 100);
    assert_eq!(config.effective_max_bytes("application/json"), 100);
    config.max_bytes = 500 * 1024 * 1024;
    assert_eq!(
        config.effective_max_bytes("image/png"),
        DEFAULT_IMAGE_MAX_BYTES
    );
    assert_eq!(
        config.effective_max_bytes("video/mp4"),
        DEFAULT_VIDEO_MAX_BYTES
    );
    assert_eq!(
        config.effective_max_bytes("application/json"),
        DEFAULT_JSON_MAX_BYTES
    );
    assert_eq!(
        config.effective_max_bytes("text/plain"),
        DEFAULT_TEXT_MAX_BYTES
    );
    assert_eq!(
        config.effective_max_bytes("text/html"),
        DEFAULT_DOCUMENT_MAX_BYTES
    );
    let env = ArtifactConfig::from_lookup(|name| match name {
        "ATRIUM_ARTIFACT_ROOT" => Some("/tmp/atrium-test-root".to_owned()),
        "ATRIUM_ARTIFACT_MAX_BYTES" => Some("1048576".to_owned()),
        "ATRIUM_ARTIFACT_IMAGE_MAX_BYTES" => Some("2048".to_owned()),
        "ATRIUM_ARTIFACT_PROJECT_QUOTA_BYTES" => Some("4096".to_owned()),
        "ATRIUM_ARTIFACT_PROJECT_QUOTA_COUNT" => Some("unlimited".to_owned()),
        "ATRIUM_ARTIFACT_SOFT_DELETE_GRACE_SECONDS" => Some("0".to_owned()),
        "ATRIUM_ARTIFACT_TOMBSTONE_RETENTION_SECONDS" => Some("60".to_owned()),
        "ATRIUM_ARTIFACT_DEFAULT_RETENTION_SECONDS" => Some("120".to_owned()),
        _ => None,
    });
    assert_eq!(env.root.to_string_lossy(), "/tmp/atrium-test-root");
    assert_eq!(env.max_bytes, 1_048_576);
    assert_eq!(env.image_max_bytes, 2048);
    assert_eq!(env.project_max_bytes, Some(4096));
    assert_eq!(env.project_max_count, None);
    assert_eq!(env.soft_delete_grace_seconds, 0);
    assert_eq!(env.tombstone_retention_seconds, 60);
    assert_eq!(env.default_retention_seconds, Some(120));
    assert_eq!(env.default_retention(), Some(time::Duration::seconds(120)));
    let default_env = ArtifactConfig::from_lookup(|_| None);
    assert_eq!(
        default_env.project_max_bytes,
        Some(DEFAULT_PROJECT_QUOTA_BYTES)
    );
    let policy = CleanupPolicy::from_config(&env);
    assert_eq!(policy.soft_delete_grace, time::Duration::ZERO);
    assert_eq!(policy.tombstone_retention, time::Duration::seconds(60));
    assert!(config.request_body_cap(100) > 100);
}

#[test]
fn image_and_video_decoder_caps_reject_bombs_and_malformed_headers() {
    let mut config = ArtifactConfig::new(std::env::temp_dir(), 1024 * 1024);
    config.max_image_dimension = 100;
    config.max_image_pixels = 5_000;
    config.max_video_duration_ms = 10_000;

    let mut png = b"\x89PNG\r\n\x1a\n".to_vec();
    png.extend_from_slice(&13_u32.to_be_bytes());
    png.extend_from_slice(b"IHDR");
    png.extend_from_slice(&10_u32.to_be_bytes());
    png.extend_from_slice(&20_u32.to_be_bytes());
    png.extend_from_slice(&[8, 2, 0, 0, 0]);
    png.extend_from_slice(&[0; 4]);
    let info = validate_media_constraints("image/png", &png, png.len() as u64, &config)
        .expect("valid PNG header");
    assert_eq!((info.width, info.height), (Some(10), Some(20)));

    let mut too_wide = png.clone();
    too_wide[16..20].copy_from_slice(&101_u32.to_be_bytes());
    assert!(matches!(
        validate_media_constraints("image/png", &too_wide, too_wide.len() as u64, &config),
        Err(ArtifactInspectionError::MediaLimit(_))
    ));
    let mut too_many_pixels = png.clone();
    too_many_pixels[16..20].copy_from_slice(&90_u32.to_be_bytes());
    too_many_pixels[20..24].copy_from_slice(&90_u32.to_be_bytes());
    assert!(matches!(
        validate_media_constraints(
            "image/png",
            &too_many_pixels,
            too_many_pixels.len() as u64,
            &config
        ),
        Err(ArtifactInspectionError::MediaLimit(_))
    ));
    let mut zero_dim = png.clone();
    zero_dim[16..20].copy_from_slice(&0_u32.to_be_bytes());
    assert!(matches!(
        validate_media_constraints("image/png", &zero_dim, zero_dim.len() as u64, &config),
        Err(ArtifactInspectionError::MalformedMedia(_))
    ));
    // Legacy P2 minimal magic fixture remains acceptable without IHDR.
    assert!(
        validate_media_constraints("image/png", b"\x89PNG\r\n\x1a\nlegacy", 14, &config).is_ok()
    );

    let gif = b"GIF89a\x0a\x00\x14\x00";
    let info = validate_media_constraints("image/gif", gif, gif.len() as u64, &config)
        .expect("valid GIF header");
    assert_eq!((info.width, info.height), (Some(10), Some(20)));

    let mp4_ok = mp4_fixture(5_000);
    let info = validate_media_constraints("video/mp4", &mp4_ok, mp4_ok.len() as u64, &config)
        .expect("valid MP4");
    assert_eq!(info.duration_ms, Some(5_000));
    let mp4_long = mp4_fixture(20_000);
    assert!(matches!(
        validate_media_constraints("video/mp4", &mp4_long, mp4_long.len() as u64, &config),
        Err(ArtifactInspectionError::MediaLimit(_))
    ));

    let webm_ok = webm_fixture(5_000.0);
    let info = validate_media_constraints("video/webm", &webm_ok, webm_ok.len() as u64, &config)
        .expect("valid WebM");
    assert_eq!(info.duration_ms, Some(5_000));
    let webm_long = webm_fixture(20_000.0);
    assert!(matches!(
        validate_media_constraints("video/webm", &webm_long, webm_long.len() as u64, &config),
        Err(ArtifactInspectionError::MediaLimit(_))
    ));
    assert!(matches!(
        validate_media_constraints("video/webm", b"\x1a\x45\xdf\xa3\x80", 5, &config),
        Err(ArtifactInspectionError::MalformedMedia(_))
    ));

    let malformed_webp = b"RIFF1234WEBPXXXX";
    assert!(matches!(
        validate_media_constraints(
            "image/webp",
            malformed_webp,
            malformed_webp.len() as u64,
            &config
        ),
        Err(ArtifactInspectionError::MalformedMedia(_))
    ));
}

fn webm_fixture(duration_ms: f32) -> Vec<u8> {
    let mut bytes = vec![0x1A, 0x45, 0xDF, 0xA3, 0x80];
    let mut info = Vec::new();
    // TimecodeScale = 1_000_000 ns (0x0F4240)
    info.extend_from_slice(&[0x2A, 0xD7, 0xB1, 0x83, 0x0F, 0x42, 0x40]);
    // Duration (float32)
    info.extend_from_slice(&[0x44, 0x89, 0x84]);
    info.extend_from_slice(&duration_ms.to_be_bytes());
    let mut segment = Vec::new();
    segment.extend_from_slice(&[
        0x15,
        0x49,
        0xA9,
        0x66,
        0x80 | u8::try_from(info.len()).expect("info size"),
    ]);
    segment.extend_from_slice(&info);
    bytes.extend_from_slice(&[
        0x18,
        0x53,
        0x80,
        0x67,
        0x80 | u8::try_from(segment.len()).expect("segment size"),
    ]);
    bytes.extend_from_slice(&segment);
    bytes
}

fn mp4_fixture(duration_ms: u32) -> Vec<u8> {
    let mut bytes = Vec::new();
    bytes.extend_from_slice(&16_u32.to_be_bytes());
    bytes.extend_from_slice(b"ftypmp42\x00\x00\x00\x00");
    let mut mvhd = Vec::new();
    mvhd.extend_from_slice(&[0, 0, 0, 0]);
    mvhd.extend_from_slice(&[0; 8]);
    mvhd.extend_from_slice(&1000_u32.to_be_bytes());
    mvhd.extend_from_slice(&duration_ms.to_be_bytes());
    let moov_size = u32::try_from(8 + 8 + mvhd.len()).unwrap();
    bytes.extend_from_slice(&moov_size.to_be_bytes());
    bytes.extend_from_slice(b"moov");
    bytes.extend_from_slice(&u32::try_from(8 + mvhd.len()).unwrap().to_be_bytes());
    bytes.extend_from_slice(b"mvhd");
    bytes.extend_from_slice(&mvhd);
    bytes
}

#[test]
fn secret_scanner_flags_tokens_passwords_and_json_secrets_without_echo() {
    assert!(scan_bytes_for_secrets(
        "text/plain",
        b"Authorization: Bearer atr_pat_TEST_pure_artifact_secret"
    ));
    assert!(scan_bytes_for_secrets(
        "text/plain",
        b"login password=TEST_PureArtifactSecret"
    ));
    assert!(scan_bytes_for_secrets(
        "application/json",
        br#"{"password":"TEST_PureArtifactSecret","ok":true}"#
    ));
    assert!(scan_bytes_for_secrets(
        "text/html",
        b"<html><body>token=TEST_PureArtifactToken</body></html>"
    ));
    assert!(!scan_bytes_for_secrets("text/plain", b"hello world\n"));
    assert!(!scan_bytes_for_secrets(
        "application/json",
        br#"{"ok":true,"count":2}"#
    ));
    assert!(!scan_bytes_for_secrets(
        "image/png",
        b"binary-secret-not-scanned"
    ));
}

#[test]
fn storage_staging_temp_cleanup_and_verified_commit_are_safe() {
    let root = std::env::temp_dir().join(format!("atrium-p401-pure-{}", Uuid::now_v7()));
    let store = ArtifactStore::new(ArtifactConfig::new(root.clone(), 1024));
    store.check_writable().expect("root writable");
    let bytes = png_upload_fixture();
    let mut staged = store.stage_upload().expect("stage");
    let staged_path = staged.path().to_path_buf();
    staged.append(&bytes).expect("append");
    staged.finish().expect("finish");
    let hex = staged.sha256_hex();
    assert_eq!(hex, sha256_hex(&bytes));
    let key = store.commit_staged(staged, &hex).expect("commit");
    assert_eq!(key, storage_key_for(&hex));
    assert!(!staged_path.exists());
    assert_eq!(
        store
            .read_blob_verified(&key, &format!("sha256:{hex}"), Some(bytes.len() as u64))
            .expect("read verified"),
        bytes
    );
    assert!(matches!(
        store.read_blob_verified(&key, &format!("sha256:{}", "0".repeat(64)), None),
        Err(atrium_server::artifacts::ArtifactStoreError::HashMismatch)
    ));
    assert_eq!(
        store.inspect_stored_blob(&key).expect("inspect"),
        StoredBlobCheck::Present {
            size_bytes: bytes.len() as u64,
            sha256_hex: hex.clone()
        }
    );
    assert_eq!(
        store.probe_stored_blob(&key).expect("probe"),
        StoredBlobProbe::Present {
            size_bytes: bytes.len() as u64
        }
    );
    // A same-size content change keeps the metadata probe cheap (no hash) while full inspection
    // detects the corruption when a selected image is actually verified.
    let blob_path = store.open_blob_path(&key).expect("blob path");
    fs::write(&blob_path, vec![b'x'; bytes.len()]).expect("rewrite same size");
    assert_eq!(
        store.probe_stored_blob(&key).expect("probe changed"),
        StoredBlobProbe::Present {
            size_bytes: bytes.len() as u64
        }
    );
    assert!(matches!(
        store.inspect_stored_blob(&key).expect("inspect changed"),
        StoredBlobCheck::Present { sha256_hex, .. } if sha256_hex != hex
    ));
    assert!(matches!(
        store.read_blob_verified(&key, &format!("sha256:{hex}"), Some(bytes.len() as u64)),
        Err(atrium_server::artifacts::ArtifactStoreError::HashMismatch)
    ));
    fs::write(&blob_path, &bytes).expect("restore blob");
    for wrong_size in [bytes.len() - 1, bytes.len() + 1] {
        assert!(matches!(
            store.read_blob_verified(&key, &format!("sha256:{hex}"), Some(wrong_size as u64)),
            Err(atrium_server::artifacts::ArtifactStoreError::HashMismatch)
        ));
    }
    // Staging dropped without promotion cleans its temp file.
    let mut abandoned = store.stage_upload().expect("stage abandoned");
    let abandoned_path = abandoned.path().to_path_buf();
    abandoned.append(b"partial").expect("append");
    drop(abandoned);
    assert!(!abandoned_path.exists());
    // Orphan temp cleanup removes stale regular temp files but never follows symlinks.
    let stale = root.join(".tmp").join("upload-stale");
    fs::write(&stale, b"stale").expect("write stale");
    let removed = store
        .cleanup_temp_files(Duration::ZERO)
        .expect("cleanup temps");
    assert!(removed >= 1);
    assert!(!stale.exists());
    assert_eq!(store.scan_stored_blobs().expect("scan").len(), 1);
    let _ = store.remove_blob(&key).expect("remove");
    assert!(matches!(
        store.inspect_stored_blob(&key).expect("inspect missing"),
        StoredBlobCheck::Missing
    ));
    assert!(matches!(
        store.probe_stored_blob(&key).expect("probe missing"),
        StoredBlobProbe::Missing
    ));
    let _ = fs::remove_dir_all(&root);
}

fn png_upload_fixture() -> Vec<u8> {
    let mut bytes = b"\x89PNG\r\n\x1a\n".to_vec();
    bytes.extend_from_slice(&13_u32.to_be_bytes());
    bytes.extend_from_slice(b"IHDR");
    bytes.extend_from_slice(&2_u32.to_be_bytes());
    bytes.extend_from_slice(&2_u32.to_be_bytes());
    bytes.extend_from_slice(&[8, 2, 0, 0, 0]);
    bytes.extend_from_slice(&[0; 4]);
    bytes.extend_from_slice(b"payload");
    bytes
}

#[test]
fn storage_rejects_symlink_blob_paths_on_unix() {
    #[cfg(unix)]
    {
        use std::os::unix::fs::symlink;
        let root = std::env::temp_dir().join(format!("atrium-p401-symlink-{}", Uuid::now_v7()));
        let outside = std::env::temp_dir().join(format!("atrium-p401-outside-{}", Uuid::now_v7()));
        fs::create_dir_all(&root).unwrap();
        fs::write(&outside, b"outside-secret").unwrap();
        let bytes = b"payload";
        let hex = sha256_hex(bytes);
        let parent = root.join("sha256").join(&hex[0..2]).join(&hex[2..4]);
        fs::create_dir_all(&parent).unwrap();
        symlink(&outside, parent.join(&hex)).unwrap();
        let store = ArtifactStore::new(ArtifactConfig::new(root.clone(), 1024));
        assert!(store.read_blob(&storage_key_for(&hex)).is_err());
        assert!(matches!(
            store.remove_blob(&storage_key_for(&hex)),
            Err(atrium_server::artifacts::ArtifactStoreError::UnsafePath)
        ));
        assert!(matches!(
            store.scan_stored_blobs().expect("scan").as_slice(),
            []
        ));
        let mut staged = store.stage_upload().unwrap();
        staged.append(bytes).unwrap();
        assert!(store.commit_staged(staged, &hex).is_err());
        assert_eq!(fs::read(&outside).unwrap(), b"outside-secret");
        // Orphan temp cleanup must not follow a symlink pointing outside the root.
        let temp_link = root.join(".tmp").join("upload-evil");
        symlink(&outside, &temp_link).unwrap();
        let _ = store
            .cleanup_temp_files(Duration::ZERO)
            .expect("temp cleanup");
        assert_eq!(fs::read(&outside).unwrap(), b"outside-secret");
        let _ = fs::remove_file(&outside);
        let _ = fs::remove_dir_all(&root);
    }
}
