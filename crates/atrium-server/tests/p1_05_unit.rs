//! P1-05 unit tests for token secret generation/prefix rules, hashing, constant-time comparison
//! helpers, scope catalog validation and scope matching.

use atrium_contracts::Scope;
use atrium_server::tokens::{
    AGENT_TOKEN_PREFIX, PAT_TOKEN_PREFIX, TOKEN_HASH_HEX_LEN, TOKEN_RANDOM_CHARS, TokenKind,
    agent_scope_selection_valid, constant_time_equals, generate_token, hash_token,
    parse_token_kind, pat_scope_selection_valid, scopes_satisfy, scopes_satisfy_any,
    token_matches_kind, verify_token_hash,
};

#[test]
fn generated_pat_and_agent_tokens_use_prefixes_entropy_and_redacted_debug() {
    let pat = generate_token(TokenKind::Pat).expect("generate PAT");
    assert!(pat.token.starts_with(PAT_TOKEN_PREFIX));
    assert_eq!(pat.token.len(), PAT_TOKEN_PREFIX.len() + TOKEN_RANDOM_CHARS);
    assert_eq!(parse_token_kind(&pat.token), Some(TokenKind::Pat));
    assert!(pat.token_prefix.starts_with(PAT_TOKEN_PREFIX));
    assert!(pat.token_prefix.len() <= 32);
    assert_ne!(pat.token_prefix, "");
    assert!(pat.token.starts_with(&pat.token_prefix));
    assert_ne!(pat.token_prefix, pat.token);
    assert_eq!(pat.token_hash, hash_token(&pat.token));
    assert_eq!(pat.token_hash.len(), TOKEN_HASH_HEX_LEN);
    let debug = format!("{pat:?}");
    assert!(!debug.contains(&pat.token));
    assert!(!debug.contains(&pat.token_hash));
    assert!(debug.contains("<redacted>"));

    let agent = generate_token(TokenKind::Agent).expect("generate agent token");
    assert!(agent.token.starts_with(AGENT_TOKEN_PREFIX));
    assert_eq!(
        agent.token.len(),
        AGENT_TOKEN_PREFIX.len() + TOKEN_RANDOM_CHARS
    );
    assert_eq!(parse_token_kind(&agent.token), Some(TokenKind::Agent));
    assert!(token_matches_kind(&agent.token, TokenKind::Agent));
    assert!(!token_matches_kind(&agent.token, TokenKind::Pat));

    let second = generate_token(TokenKind::Pat).expect("second PAT");
    assert_ne!(pat.token, second.token);
    assert_ne!(pat.token_hash, second.token_hash);
}

#[test]
fn malformed_tokens_are_rejected_without_echo_or_panics() {
    for candidate in [
        "",
        "atr_pat_",
        "atr_pat_short",
        "atr_agt_short",
        "Bearer atr_pat_extra",
        "atr_unknown_01234567890123456789012345678901234567890",
        "atr_pat_0123456789012345678901234567890123456789012 ",
        "atr_pat_012345678901234567890123456789012345678901=",
        "atr_pat_!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!",
    ] {
        assert_eq!(
            parse_token_kind(candidate),
            None,
            "candidate: {candidate:?}"
        );
    }
    let valid = generate_token(TokenKind::Pat).expect("PAT");
    let wrong_length = format!("{}x", valid.token);
    assert_eq!(parse_token_kind(&wrong_length), None);
    let wrong_prefix = valid.token.replacen(PAT_TOKEN_PREFIX, "atr_patX", 1);
    assert_eq!(parse_token_kind(&wrong_prefix), None);
}

#[test]
fn hash_verification_is_constant_time_and_matches_auth_helpers() {
    let token = "atr_pat_TEST_p105_never_logged";
    let hash = hash_token(token);
    assert_eq!(hash, atrium_server::auth::hash_secret(token));
    assert!(verify_token_hash(token, &hash));
    assert!(!verify_token_hash("atr_pat_TEST_p105_other", &hash));
    assert!(!verify_token_hash(token, &hash[..hash.len() - 1]));
    assert!(!verify_token_hash(token, ""));
    assert!(constant_time_equals(b"same", b"same"));
    assert!(!constant_time_equals(b"same", b"diff"));
    assert!(!constant_time_equals(b"same", b"sam"));
}

#[test]
fn scope_catalog_validation_separates_pat_and_agent_scopes() {
    let scope = |value: &str| Scope::parse(value).expect("scope syntax");
    assert!(pat_scope_selection_valid(&[
        scope("project:read"),
        scope("project:write"),
        scope("task:read"),
        scope("run:read"),
        scope("artifact:write"),
        scope("capture:write"),
        scope("knowledge:propose"),
        scope("events:read"),
    ]));
    assert!(!pat_scope_selection_valid(&[]));
    assert!(!pat_scope_selection_valid(&[scope("worker:claim")]));
    assert!(!pat_scope_selection_valid(&[scope("unknown:read")]));

    assert!(agent_scope_selection_valid(&[
        scope("worker:register"),
        scope("worker:heartbeat"),
        scope("worker:claim"),
        scope("worker:lease"),
        scope("worker:events"),
        scope("worker:result"),
    ]));
    assert!(!agent_scope_selection_valid(&[]));
    assert!(!agent_scope_selection_valid(&[scope("project:read")]));
    assert!(!agent_scope_selection_valid(&[scope("worker:bogus")]));
}

#[test]
fn scope_matching_handles_exact_and_resource_wildcards() {
    let scopes = vec![
        Scope::parse("project:read").expect("scope"),
        Scope::parse("task:*").expect("scope"),
    ];
    assert!(scopes_satisfy(&scopes, "project:read"));
    assert!(!scopes_satisfy(&scopes, "project:write"));
    assert!(scopes_satisfy(&scopes, "task:write"));
    assert!(scopes_satisfy(&scopes, "task:queue"));
    assert!(scopes_satisfy(&scopes, "task:*"));
    assert!(scopes_satisfy_any(&scopes, &["run:read", "project:read"]));
    assert!(!scopes_satisfy_any(&scopes, &["run:read", "worker:claim"]));
}
