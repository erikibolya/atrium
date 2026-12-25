//! P1-03 unit-level checks for public accounts module surfaces and constants.

use atrium_server::accounts::{
    BootstrapOwnerInput, DEFAULT_INVITE_TTL, DEFAULT_PASSWORD_RESET_TTL,
    MAX_ACCOUNTS_JSON_BODY_BYTES,
};

#[test]
fn bootstrap_input_debug_redacts_password() {
    let input =
        BootstrapOwnerInput::new("owner@example.test", "Owner", "TEST_BootstrapSecret!Value");
    let debug = format!("{input:?}");
    assert!(debug.contains("owner@example.test"));
    assert!(debug.contains("<redacted>"));
    assert!(!debug.contains("TEST_BootstrapSecret!Value"));
}

#[test]
fn default_ttls_and_body_cap_match_contract_decisions() {
    assert_eq!(DEFAULT_INVITE_TTL.whole_days(), 7);
    assert_eq!(DEFAULT_PASSWORD_RESET_TTL.whole_minutes(), 30);
    assert_eq!(MAX_ACCOUNTS_JSON_BODY_BYTES, 64 * 1024);
}
