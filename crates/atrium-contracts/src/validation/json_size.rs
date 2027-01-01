//! Queue limits apply both to the compact JSON sent over HTTP and to the
//! UTF-8 bytes PostgreSQL counts in `octet_length(value::jsonb::text)`.

use serde_json::Value;

/// Byte sizes for the same JSON value in the two queue representations.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct JsonSize {
    /// Compact `serde_json` encoding.
    pub compact: usize,
    /// PostgreSQL `jsonb::text`, including separator spaces and decimal expansion.
    pub jsonb_text: usize,
}

impl JsonSize {
    /// Measures a value after any redaction or normalization the caller requires.
    ///
    /// # Errors
    ///
    /// Returns the serialization error if the compact representation cannot be written.
    pub fn measure(value: &Value) -> serde_json::Result<Self> {
        let compact = serde_json::to_vec(value)?.len();
        let mut jsonb_text = compact;
        adjust_size(value, &mut jsonb_text);
        Ok(Self {
            compact,
            jsonb_text,
        })
    }

    /// The minimum limit that admits both representations.
    #[must_use]
    pub fn required(self) -> usize {
        self.compact.max(self.jsonb_text)
    }
}

// UTF-8 string and escape lengths agree. Count only structural commas and
// colons, leaving punctuation in keys, logs and other strings alone.
fn adjust_size(value: &Value, bytes: &mut usize) {
    match value {
        Value::Array(values) => {
            *bytes = bytes.saturating_add(values.len().saturating_sub(1));
            for child in values {
                adjust_size(child, bytes);
            }
        }
        Value::Object(fields) => {
            *bytes = bytes
                .saturating_add(fields.len())
                .saturating_add(fields.len().saturating_sub(1));
            for child in fields.values() {
                adjust_size(child, bytes);
            }
        }
        Value::Number(number) if number.is_f64() => {
            let token = number.to_string();
            *bytes = bytes
                .saturating_sub(token.len())
                .saturating_add(decimal_bytes(&token));
        }
        _ => {}
    }
}

// serde_json emits finite floats either as decimals or in normalized
// scientific notation with one digit before the point. PostgreSQL numeric
// expands the exponent and preserves the resulting fractional scale.
fn decimal_bytes(token: &str) -> usize {
    if token == "-0.0" {
        return "0.0".len();
    }
    let Some((mantissa, exponent)) = token.split_once('e') else {
        return token.len();
    };
    let Ok(exponent) = exponent.parse::<i32>() else {
        return usize::MAX;
    };
    let sign = usize::from(mantissa.starts_with('-'));
    let fraction = mantissa
        .split_once('.')
        .map_or(0, |(_, digits)| digits.len());
    let shift = exponent.unsigned_abs() as usize;
    if exponent < 0 {
        // 1.23e-4 -> 0.000123
        sign + 2 + shift + fraction
    } else if shift >= fraction {
        // 1.23e4 -> 12300
        sign + 1 + shift
    } else {
        // 1.234e2 -> 123.4
        sign + 2 + fraction
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn measured_decimal_metadata_survives_the_http_decoder_unchanged() {
        let payload = serde_json::json!({"samples": vec![1e-23; 2_000]});
        let bytes = serde_json::to_vec(&payload).unwrap();
        let received: Value = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(received["samples"][0], payload["samples"][0]);
        assert_eq!(
            JsonSize::measure(&received).unwrap(),
            JsonSize::measure(&payload).unwrap()
        );
        assert!(JsonSize::measure(&received).unwrap().required() <= 60 * 1024);
    }
}
