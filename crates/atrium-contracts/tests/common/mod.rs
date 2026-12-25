#![allow(dead_code)]

use std::fmt::Debug;
use std::str::FromStr;

use atrium_contracts::Sha256Hash;
use atrium_contracts::time::Timestamp;

pub const PROJECT_ID: &str = "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e00";
pub const REQUEST_ID: &str = "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e01";
pub const ACCOUNT_ID: &str = "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e02";
pub const TASK_ID: &str = "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e03";
pub const RUN_ID: &str = "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e04";
pub const ACCOUNT2_ID: &str = "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e05";
pub const SESSION_ID: &str = "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e06";
pub const INVITE_ID: &str = "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e07";
pub const RESET_ID: &str = "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e08";
pub const PAT_ID: &str = "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e09";
pub const AGENT_TOKEN_ID: &str = "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e0a";
pub const ROLE_ID: &str = "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e0b";
pub const AGENT_INSTANCE_ID: &str = "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e0c";
pub const TEAM_ID: &str = "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e0e";
pub const WORKER_ID: &str = "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e0d";
pub const COMMAND_ID: &str = "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e10";
pub const LEASE_ID: &str = "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e11";
pub const EVENT_ID: &str = "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e12";
pub const SECOND_EVENT_ID: &str = "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e13";
pub const AUDIT_ID: &str = "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e14";
pub const ARTIFACT_ID: &str = "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e15";
pub const REVIEW_DECISION_ID: &str = "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e16";
pub const DESIGN_STUDY_ID: &str = "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e17";
pub const DESIGN_VARIANT_ID: &str = "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e18";
pub const DESIGN_DECISION_ID: &str = "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e19";
pub const KNOWLEDGE_DOC_ID: &str = "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e1a";
pub const RENDER_REQUEST_ID: &str = "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e20";
pub const CAPTURE_ID: &str = "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e30";
pub const ROUND_ID: &str = "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e31";
pub const ANNOTATION_ID: &str = "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e32";

pub const HASH: &str = "sha256:0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";
pub const HASH2: &str = "sha256:1111111111111111111111111111111111111111111111111111111111111111";

pub const CREATED_AT: &str = "2026-12-15T12:34:56.789Z";
pub const UPDATED_AT: &str = "2026-12-15T12:35:56.789Z";
pub const ISSUED_AT: &str = "2026-12-15T12:34:56.789Z";
pub const EXPIRES_AT: &str = "2026-12-15T12:36:56.789Z";

pub const FAKE_PAT_TOKEN: &str = "atr_pat_TEST_fixture_token_value_0001";
pub const FAKE_AGENT_TOKEN: &str = "atr_agt_TEST_fixture_token_value_0001";

pub fn id<T: FromStr>(value: &str) -> T
where
    T::Err: Debug,
{
    value.parse().expect("valid fixture id")
}

pub fn ts(value: &str) -> Timestamp {
    value.parse().expect("valid fixture timestamp")
}

pub fn hash(value: &str) -> Sha256Hash {
    value.parse().expect("valid fixture hash")
}
