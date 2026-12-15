//! Opaque keyset pagination cursors `(created_at, id)` for accounts, invites and resets.
//!
//! Cursors are base64url-encoded, versioned JSON payloads bound to an endpoint and filter scope.
//! Malformed, tampered or filter-mismatched cursors return `400 invalid_cursor`.

use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use serde::{Deserialize, Serialize};
use time::OffsetDateTime;
use uuid::Uuid;

use crate::error::{ApiError, ErrorCode};

const CURSOR_VERSION: u8 = 1;

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct CursorPayload {
    v: u8,
    kind: String,
    scope: String,
    ts_micros: i64,
    id: Uuid,
}

/// Decoded keyset position plus the bound endpoint/filter scope from a cursor payload.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct KeysetPosition {
    pub scope: String,
    pub created_at: OffsetDateTime,
    pub id: Uuid,
}

fn invalid_cursor() -> ApiError {
    ApiError::new(ErrorCode::InvalidCursor, "Pagination cursor is invalid.")
}

/// Encodes a keyset cursor bound to `kind` (endpoint) and `scope` (filters/sort).
pub(crate) fn encode_cursor(
    kind: &str,
    scope: &str,
    created_at: OffsetDateTime,
    id: Uuid,
) -> Result<String, ApiError> {
    let micros = i64::try_from(created_at.unix_timestamp_nanos() / 1_000)
        .map_err(|_| ApiError::internal_error())?;
    let payload = CursorPayload {
        v: CURSOR_VERSION,
        kind: kind.to_owned(),
        scope: scope.to_owned(),
        ts_micros: micros,
        id,
    };
    let json = serde_json::to_vec(&payload).map_err(|_| ApiError::internal_error())?;
    Ok(URL_SAFE_NO_PAD.encode(json))
}

/// Decodes and validates a cursor against the expected endpoint `kind` and filter `scope`.
pub(crate) fn decode_cursor(
    kind: &str,
    scope: &str,
    cursor: &str,
) -> Result<KeysetPosition, ApiError> {
    let bytes = URL_SAFE_NO_PAD
        .decode(cursor.as_bytes())
        .map_err(|_| invalid_cursor())?;
    let payload: CursorPayload = serde_json::from_slice(&bytes).map_err(|_| invalid_cursor())?;
    if payload.v != CURSOR_VERSION || payload.kind != kind || payload.scope != scope {
        return Err(invalid_cursor());
    }
    let nanos = i128::from(payload.ts_micros) * 1_000;
    let created_at =
        OffsetDateTime::from_unix_timestamp_nanos(nanos).map_err(|_| invalid_cursor())?;
    Ok(KeysetPosition {
        scope: payload.scope,
        created_at,
        id: payload.id,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixed_time() -> OffsetDateTime {
        OffsetDateTime::from_unix_timestamp(1_800_000_000).expect("fixed time")
    }

    #[test]
    fn cursor_roundtrips_and_is_bound_to_kind_and_scope() {
        let id = Uuid::now_v7();
        let cursor = encode_cursor("accounts", "status=active", fixed_time(), id).expect("encode");
        let decoded = decode_cursor("accounts", "status=active", &cursor).expect("decode");
        assert_eq!(decoded.id, id);
        assert_eq!(decoded.created_at, fixed_time());
        assert_eq!(decoded.scope, "status=active");

        assert!(decode_cursor("invites", "status=active", &cursor).is_err());
        assert!(decode_cursor("accounts", "status=disabled", &cursor).is_err());
    }

    #[test]
    fn malformed_or_tampered_cursor_is_rejected() {
        assert!(decode_cursor("accounts", "", "not-a-cursor").is_err());
        let id = Uuid::now_v7();
        let cursor = encode_cursor("accounts", "", fixed_time(), id).expect("encode");
        let mut bytes = URL_SAFE_NO_PAD
            .decode(cursor.as_bytes())
            .expect("decode b64");
        bytes[0] ^= 0xff;
        let tampered = URL_SAFE_NO_PAD.encode(bytes);
        assert!(decode_cursor("accounts", "", &tampered).is_err());
    }
}
