//! Opaque PAT/agent-token secret generation, prefix rules and hashing helpers.
//!
//! PAT secrets start with `atr_pat_` and agent-token secrets start with `atr_agt_`. Each secret
//! carries 256 bits of OS CSPRNG entropy encoded as 43 unpadded base64url characters. Only the
//! lowercase hexadecimal SHA-256 hash and a short non-secret display prefix (`atr_pat_`/`atr_agt_`
//! plus the first 8 random characters) are persisted. Plaintext secrets are returned once on
//! create/rotate and are redacted from `Debug` output.

use std::fmt;

use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use sha2::{Digest, Sha256};
use subtle::ConstantTimeEq;

use crate::auth::TokenError;

/// Prefix of personal access token secrets.
pub const PAT_TOKEN_PREFIX: &str = "atr_pat_";
/// Prefix of agent/worker token secrets.
pub const AGENT_TOKEN_PREFIX: &str = "atr_agt_";
/// Number of random bytes in a token secret (256 bits).
pub const TOKEN_RANDOM_BYTES: usize = 32;
/// Number of unpadded base64url characters encoding 256 random bits.
pub const TOKEN_RANDOM_CHARS: usize = 43;
/// Number of random characters kept in the non-secret display prefix.
pub const DISPLAY_PREFIX_RANDOM_CHARS: usize = 8;
/// Length in characters of a SHA-256 hex digest.
pub const TOKEN_HASH_HEX_LEN: usize = 64;

const HEX_DIGITS: &[u8; 16] = b"0123456789abcdef";

/// Kind of bearer token secret.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TokenKind {
    /// Personal access token (`atr_pat_`).
    Pat,
    /// Agent/worker token (`atr_agt_`).
    Agent,
}

impl TokenKind {
    /// Returns the secret prefix for this token kind.
    #[must_use]
    pub const fn prefix(self) -> &'static str {
        match self {
            Self::Pat => PAT_TOKEN_PREFIX,
            Self::Agent => AGENT_TOKEN_PREFIX,
        }
    }

    /// Returns a stable non-secret kind label used in audit metadata.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Pat => "pat",
            Self::Agent => "agent_token",
        }
    }
}

/// Newly generated token secret material.
///
/// `Debug` never prints the plaintext secret or its hash. Callers serialize `token` only in the
/// one-time create/rotate response and must never log or audit it.
#[derive(Clone, PartialEq, Eq)]
pub struct GeneratedToken {
    /// Token kind.
    pub kind: TokenKind,
    /// Plaintext secret returned once (`atr_pat_...` or `atr_agt_...`).
    pub token: String,
    /// Non-secret display prefix stored in the database.
    pub token_prefix: String,
    /// SHA-256 hex digest stored in the database.
    pub token_hash: String,
}

impl fmt::Debug for GeneratedToken {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("GeneratedToken")
            .field("kind", &self.kind)
            .field("token", &"<redacted>")
            .field("token_prefix", &self.token_prefix)
            .field("token_hash", &"<redacted>")
            .finish()
    }
}

/// Generates a new 256-bit token secret of `kind`.
///
/// # Errors
///
/// Returns [`TokenError`] when the operating system CSPRNG fails.
pub fn generate_token(kind: TokenKind) -> Result<GeneratedToken, TokenError> {
    let mut bytes = [0_u8; TOKEN_RANDOM_BYTES];
    getrandom::fill(&mut bytes)?;
    let encoded = URL_SAFE_NO_PAD.encode(bytes);
    debug_assert_eq!(encoded.len(), TOKEN_RANDOM_CHARS);
    let token = format!("{}{}", kind.prefix(), encoded);
    let token_prefix = format!(
        "{}{}",
        kind.prefix(),
        encoded
            .chars()
            .take(DISPLAY_PREFIX_RANDOM_CHARS)
            .collect::<String>()
    );
    let token_hash = hash_token(&token);
    Ok(GeneratedToken {
        kind,
        token,
        token_prefix,
        token_hash,
    })
}

/// Returns the token kind encoded by the non-secret prefix, or `None` when the token does not
/// match the strict `<prefix><43 base64url chars>` shape.
#[must_use]
pub fn parse_token_kind(token: &str) -> Option<TokenKind> {
    let kind = if token.starts_with(PAT_TOKEN_PREFIX) {
        TokenKind::Pat
    } else if token.starts_with(AGENT_TOKEN_PREFIX) {
        TokenKind::Agent
    } else {
        return None;
    };
    let random = token.strip_prefix(kind.prefix())?;
    if random.len() != TOKEN_RANDOM_CHARS {
        return None;
    }
    let decoded = URL_SAFE_NO_PAD.decode(random.as_bytes()).ok()?;
    (decoded.len() == TOKEN_RANDOM_BYTES).then_some(kind)
}

/// Returns true when `token` has the strict shape for `kind`.
#[must_use]
pub fn token_matches_kind(token: &str, kind: TokenKind) -> bool {
    parse_token_kind(token) == Some(kind)
}

/// Computes the lowercase hexadecimal SHA-256 digest of `token`.
///
/// Never log the input; only this digest is persisted.
#[must_use]
pub fn hash_token(token: &str) -> String {
    let digest = Sha256::digest(token.as_bytes());
    let mut output = String::with_capacity(TOKEN_HASH_HEX_LEN);
    for byte in digest {
        output.push(char::from(HEX_DIGITS[usize::from(byte >> 4)]));
        output.push(char::from(HEX_DIGITS[usize::from(byte & 0x0f)]));
    }
    output
}

/// Verifies a candidate token against a stored SHA-256 hex digest in constant time.
#[must_use]
pub fn verify_token_hash(token: &str, stored_hash: &str) -> bool {
    let computed = hash_token(token);
    constant_time_equals(computed.as_bytes(), stored_hash.as_bytes())
}

/// Compares two byte slices in constant time (length mismatch returns `false`).
#[must_use]
pub fn constant_time_equals(left: &[u8], right: &[u8]) -> bool {
    if left.len() != right.len() {
        return false;
    }
    bool::from(left.ct_eq(right))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generated_tokens_have_prefix_entropy_and_redacted_debug() {
        let pat = generate_token(TokenKind::Pat).expect("pat token");
        assert!(pat.token.starts_with(PAT_TOKEN_PREFIX));
        assert_eq!(pat.token.len(), PAT_TOKEN_PREFIX.len() + TOKEN_RANDOM_CHARS);
        assert_eq!(
            parse_token_kind(&pat.token),
            Some(TokenKind::Pat),
            "pure generated pat must parse"
        );
        assert!(pat.token_prefix.starts_with(PAT_TOKEN_PREFIX));
        assert!(pat.token_prefix.len() <= 32);
        assert!(pat.token.starts_with(&pat.token_prefix));
        assert!(
            !pat.token_prefix
                .contains(&pat.token[PAT_TOKEN_PREFIX.len() + 8..])
        );
        assert_eq!(pat.token_hash, hash_token(&pat.token));
        assert_eq!(pat.token_hash.len(), TOKEN_HASH_HEX_LEN);
        let debug = format!("{pat:?}");
        assert!(!debug.contains(&pat.token));
        assert!(!debug.contains(&pat.token_hash));
        assert!(debug.contains("<redacted>"));

        let agent = generate_token(TokenKind::Agent).expect("agent token");
        assert!(agent.token.starts_with(AGENT_TOKEN_PREFIX));
        assert_eq!(parse_token_kind(&agent.token), Some(TokenKind::Agent));
        assert_ne!(pat.token, agent.token);
    }

    #[test]
    fn token_shape_validation_rejects_malformed_prefixes_and_lengths() {
        assert_eq!(parse_token_kind(""), None);
        assert_eq!(parse_token_kind("atr_pat_"), None);
        assert_eq!(parse_token_kind("atr_pat_short"), None);
        assert_eq!(
            parse_token_kind("atr_unknown_prefix_123456789012345678901234567890"),
            None
        );
        let valid = generate_token(TokenKind::Pat).expect("pat");
        let wrong_kind = valid
            .token
            .replacen(PAT_TOKEN_PREFIX, AGENT_TOKEN_PREFIX, 1);
        assert_eq!(parse_token_kind(&wrong_kind), Some(TokenKind::Agent));
        assert!(!token_matches_kind(&wrong_kind, TokenKind::Pat));
        let padded = format!("{}=", valid.token);
        assert_eq!(parse_token_kind(&padded), None);
        let mut with_space = valid.token.clone();
        with_space.push(' ');
        assert_eq!(parse_token_kind(&with_space), None);
    }

    #[test]
    fn hash_and_constant_time_helpers_verify_digests() {
        let token = "atr_pat_TEST_token_value_never_logged";
        let hash = hash_token(token);
        assert_eq!(hash, crate::auth::hash_secret(token));
        assert!(verify_token_hash(token, &hash));
        assert!(!verify_token_hash(
            "atr_pat_TEST_other_value_never_logged",
            &hash
        ));
        assert!(!verify_token_hash(token, &hash[..hash.len() - 1]));
        assert!(constant_time_equals(b"abc", b"abc"));
        assert!(!constant_time_equals(b"abc", b"abd"));
        assert!(!constant_time_equals(b"abc", b"ab"));
    }
}
