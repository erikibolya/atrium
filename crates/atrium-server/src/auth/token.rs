//! Opaque session/CSRF token generation and hashing primitives.
//!
//! Session and CSRF tokens are 256-bit CSPRNG values encoded as unpadded base64url. Only the
//! lowercase hexadecimal SHA-256 digest is persisted; comparisons of hashed secrets and CSRF
//! tokens use constant-time equality.

use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use sha2::{Digest, Sha256};
use subtle::ConstantTimeEq;
use thiserror::Error;

/// Number of random bytes in an opaque session token (256 bits).
pub const SESSION_TOKEN_BYTES: usize = 32;
/// Number of random bytes in a CSRF token (256 bits).
pub const CSRF_TOKEN_BYTES: usize = 32;
/// Length in characters of a SHA-256 hex digest.
pub const TOKEN_HASH_HEX_LEN: usize = 64;

const HEX_DIGITS: &[u8; 16] = b"0123456789abcdef";

/// Errors returned when secure randomness cannot be generated.
#[derive(Debug, Error)]
pub enum TokenError {
    /// The operating system CSPRNG failed.
    #[error("secure random number generator failed")]
    Random(#[from] getrandom::Error),
}

/// Generates a new opaque session token (256 bits, base64url without padding).
///
/// # Errors
///
/// Returns [`TokenError`] when the operating system CSPRNG fails.
pub fn generate_session_token() -> Result<String, TokenError> {
    generate_token(SESSION_TOKEN_BYTES)
}

/// Generates a new opaque CSRF token (256 bits, base64url without padding).
///
/// # Errors
///
/// Returns [`TokenError`] when the operating system CSPRNG fails.
pub fn generate_csrf_token() -> Result<String, TokenError> {
    generate_token(CSRF_TOKEN_BYTES)
}

fn generate_token(bytes_len: usize) -> Result<String, TokenError> {
    let mut bytes = vec![0_u8; bytes_len];
    getrandom::fill(&mut bytes)?;
    Ok(URL_SAFE_NO_PAD.encode(bytes))
}

/// Returns the lowercase hexadecimal SHA-256 digest of `secret`.
///
/// Never log the input; only digests are persisted or compared.
#[must_use]
pub fn hash_secret(secret: &str) -> String {
    let digest = Sha256::digest(secret.as_bytes());
    let mut output = String::with_capacity(TOKEN_HASH_HEX_LEN);
    for byte in digest {
        output.push(char::from(HEX_DIGITS[usize::from(byte >> 4)]));
        output.push(char::from(HEX_DIGITS[usize::from(byte & 0x0f)]));
    }
    output
}

/// Verifies a candidate secret against a stored SHA-256 hex digest in constant time.
#[must_use]
pub fn verify_hashed_secret(candidate: &str, expected_hash: &str) -> bool {
    let computed = hash_secret(candidate);
    constant_time_eq(computed.as_bytes(), expected_hash.as_bytes())
}

/// Compares two byte slices in constant time (length mismatch returns false).
#[must_use]
pub fn constant_time_eq(left: &[u8], right: &[u8]) -> bool {
    if left.len() != right.len() {
        return false;
    }
    bool::from(left.ct_eq(right))
}
