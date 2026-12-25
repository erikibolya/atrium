use super::*;
#[test]
fn skip_project_configuration_without_reading_or_parsing_it() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join(format!("../../target/s15-project-{}", std::process::id()));
    let checkout = root.join("checkout");
    fs::create_dir_all(&checkout).unwrap();
    fs::write(root.join(".git"), b"linked worktree").unwrap();
    assert!(!project_configuration(&checkout));
    for key in [
        "OPENCODE_CONFIG_CONTENT",
        "OPENCODE_CONFIG_DIR",
        "OPENCODE_CONFIG",
    ] {
        let config =
            OpenCodeConfig::new("http://127.0.0.1:4096").with_process_secret_env(key, "fixture");
        assert!(configuration_conflict(&config, &checkout));
    }
    for name in [
        "opencode.json",
        "opencode.jsonc",
        ".opencode.json",
        ".opencode.jsonc",
    ] {
        let file = checkout.join(name);
        fs::write(&file, b"invalid").unwrap();
        assert!(project_configuration(&checkout));
        fs::remove_file(file).unwrap();
    }
    fs::create_dir(root.join(".opencode")).unwrap();
    assert!(project_configuration(&checkout));
    fs::remove_dir_all(root).unwrap();
    assert!(project_configuration(&checkout));
}
#[test]
fn exact_match_and_switch() {
    for mode in ["off", "invalid", "shadow", "enforce"] {
        for role in [Some("programmer"), Some("qa"), Some("reviewer"), None] {
            for model in [
                Some(MODEL),
                Some("flash"),
                Some("deepseek/deepseek-flash#default"),
                None,
            ] {
                for agent in [Some("build"), Some("ambient"), Some("plan"), None] {
                    for stage in ["agent", "reviewer"] {
                        let actual = Activation::select(
                            parse(Some(mode), None),
                            stage,
                            role,
                            model,
                            agent,
                            Some("run".into()),
                        );
                        assert_eq!(
                            actual.is_some(),
                            matches!(mode, "shadow" | "enforce")
                                && role == Some("programmer")
                                && model == Some(MODEL)
                                && agent != Some("plan")
                                && stage == "agent"
                        );
                    }
                }
            }
        }
    }
    assert!(parse(Some("enforce"), Some("1")).is_none());
    assert!(parse(None, None).is_none());
    for version in [
        "opencode v2.5.0",
        "2.5.1-rc",
        "opencode v2.5.10",
        "unknown",
        "",
    ] {
        assert!(!pinned(version));
    }
    assert!(pinned("opencode v2.5.1\n"));
}
#[test]
fn accepts_only_bounded_scoped_decisions() {
    let a = Activation {
        mode: "shadow",
        run: "our-run".into(),
    };
    let row =
        json!({"guard":"anchor","mode":"shadow","decision":"wouldHaveFired","version":1,"seq":1});
    let packet = |rows: Vec<serde_json::Value>| {
        json!({"output":{"sessionID":"our-session","run":"our-run","rows":rows}}).to_string()
    };
    let good = packet(vec![row.clone()]);
    assert_eq!(a.decode("our-session", &good).len(), 1);
    for bad in [
        "garbage".into(),
        good.replace("our-session", "other"),
        good.replace("our-run", "other"),
        good.replace("anchor", "secret"),
        good.replace("wouldHaveFired", "acted"),
        good.replace("shadow", "enforce"),
        good.replace("\"seq\":1", "\"seq\":1,\"path\":\"secret\""),
        packet(vec![row.clone(); 31]),
        "x".repeat(9000),
    ] {
        assert_eq!(a.decode("our-session", &bad).len(), 0);
    }
    assert_eq!(
        a.decode("our-session", &packet(vec![row.clone(), row]))
            .len(),
        1
    );
}
#[test]
fn private_staging_rejects_missing_or_tampered_files_and_leaves_owner_alone() {
    let base = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../packages/atrium-modulator/src");
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join(format!("../../target/guard-test-{}", std::process::id()));
    fs::create_dir_all(&root).unwrap();
    let owner = root.join("owner");
    fs::create_dir_all(&owner).unwrap();
    fs::write(owner.join("opencode.json"), "{}").unwrap();
    let a = Activation {
        mode: "enforce",
        run: "our-run".into(),
    };
    assert!(a.stage(&owner, &root).is_none());
    let output = a.stage(&base, &root).unwrap();
    assert!(output.contains("our-run"));
    assert!(output.contains("programmer"));
    assert_eq!(fs::read(owner.join("opencode.json")).unwrap(), b"{}");
    let staged = root.join("atrium-modulator");
    fs::write(staged.join("profile.json"), "{}").unwrap();
    assert!(a.stage(&staged, &owner).is_none());
    fs::remove_dir_all(root).unwrap();
}

#[tokio::test]
async fn full_sink_drops_optional_events_without_sequence_gaps() {
    use crate::runtime::EventSink;
    use atrium_core::redaction::RedactionConfig;
    let (sink, mut rx) = EventSink::channel(RedactionConfig::default());
    for _ in 0..256 {
        sink.emit_log("info", "progress").await;
    }
    sink.try_modulator(&json!({"signal":"agent.modulator"}));
    assert_eq!(rx.recv().await.unwrap().worker_seq, 1);
    sink.emit_log("info", "next").await;
    for expected in 2..=257 {
        assert_eq!(rx.recv().await.unwrap().worker_seq, expected);
    }
}
