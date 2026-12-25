//! Strict RFC 3339 UTC millisecond timestamps for the wire.
//!
//! The canonical wire form is `YYYY-MM-DDTHH:MM:SS.sssZ`: UTC only, exactly three fractional digits
//! and a literal `Z` suffix (`2026-12-15T12:34:56.789Z`). Local offsets, second-only timestamps,
//! microsecond precision and numeric Unix timestamps are rejected on deserialization. The stored
//! representation is integer Unix milliseconds, so comparison and ordering are exact and
//! deterministic without pulling a date-time dependency into the contracts crate.

use std::borrow::Cow;
use std::fmt;
use std::str::FromStr;
use std::time::{SystemTime, UNIX_EPOCH};

use schemars::{JsonSchema, Schema, SchemaGenerator, json_schema};
use serde::de::Error as _;
use serde::{Deserialize, Deserializer, Serialize, Serializer};

/// Pattern for canonical UTC millisecond RFC 3339 timestamps.
pub const TIMESTAMP_PATTERN: &str =
    r"^[0-9]{4}-[0-9]{2}-[0-9]{2}T[0-9]{2}:[0-9]{2}:[0-9]{2}\.[0-9]{3}Z$";

/// Example canonical timestamp used in docs and schema examples.
pub const TIMESTAMP_EXAMPLE: &str = "2026-12-15T12:34:56.789Z";

const MILLIS_PER_DAY: i64 = 86_400_000;

/// Error returned when a timestamp is not canonical UTC millisecond RFC 3339.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TimestampError {
    /// The string does not match `YYYY-MM-DDTHH:MM:SS.sssZ`.
    InvalidFormat,
    /// The date or time component is outside its valid calendar range.
    InvalidDate,
    /// The instant is outside the representable years 0000 through 9999.
    OutOfRange,
    /// The system clock was before the Unix epoch or not representable.
    SystemClock,
}

impl fmt::Display for TimestampError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let message = match self {
            Self::InvalidFormat => "timestamp must match YYYY-MM-DDTHH:MM:SS.sssZ",
            Self::InvalidDate => "timestamp date or time component is out of range",
            Self::OutOfRange => "timestamp year must be between 0000 and 9999",
            Self::SystemClock => "system clock is not a representable UTC timestamp",
        };
        formatter.write_str(message)
    }
}

impl std::error::Error for TimestampError {}

/// Canonical UTC RFC 3339 timestamp with millisecond precision and a `Z` suffix.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Timestamp {
    unix_millis: i64,
}

impl Timestamp {
    /// Parses and validates a canonical timestamp string.
    ///
    /// # Errors
    ///
    /// Returns [`TimestampError`] when the format, calendar date or year range is invalid.
    pub fn parse(value: &str) -> Result<Self, TimestampError> {
        let bytes = value.as_bytes();
        if bytes.len() != 24 {
            return Err(TimestampError::InvalidFormat);
        }
        if bytes[4] != b'-'
            || bytes[7] != b'-'
            || bytes[10] != b'T'
            || bytes[13] != b':'
            || bytes[16] != b':'
            || bytes[19] != b'.'
            || bytes[23] != b'Z'
        {
            return Err(TimestampError::InvalidFormat);
        }
        let year = parse_digits(&bytes[0..4])?;
        let month = parse_digits(&bytes[5..7])?;
        let day = parse_digits(&bytes[8..10])?;
        let hour = parse_digits(&bytes[11..13])?;
        let minute = parse_digits(&bytes[14..16])?;
        let second = parse_digits(&bytes[17..19])?;
        let millis = parse_digits(&bytes[20..23])?;

        let month = u32::try_from(month).map_err(|_| TimestampError::InvalidDate)?;
        let day = u32::try_from(day).map_err(|_| TimestampError::InvalidDate)?;

        if !(1..=12).contains(&month)
            || day == 0
            || day > days_in_month(year, month)
            || hour > 23
            || minute > 59
            || second > 59
            || millis > 999
        {
            return Err(TimestampError::InvalidDate);
        }

        let days = days_from_civil(year, month, day);
        let unix_millis = days
            .checked_mul(MILLIS_PER_DAY)
            .and_then(|value| value.checked_add(hour * 3_600_000))
            .and_then(|value| value.checked_add(minute * 60_000))
            .and_then(|value| value.checked_add(second * 1_000))
            .and_then(|value| value.checked_add(millis))
            .ok_or(TimestampError::OutOfRange)?;
        Ok(Self { unix_millis })
    }

    /// Creates a timestamp from Unix milliseconds when it falls inside years 0000 through 9999.
    ///
    /// # Errors
    ///
    /// Returns [`TimestampError::OutOfRange`] when the instant is outside the representable range.
    pub fn from_unix_millis(unix_millis: i64) -> Result<Self, TimestampError> {
        let days = unix_millis.div_euclid(MILLIS_PER_DAY);
        let (year, _, _) = civil_from_days(days);
        if !(0..=9999).contains(&year) {
            return Err(TimestampError::OutOfRange);
        }
        Ok(Self { unix_millis })
    }

    /// Returns the current UTC system time truncated to milliseconds.
    ///
    /// # Errors
    ///
    /// Returns [`TimestampError::SystemClock`] when the host clock is before 1970 or out of range.
    pub fn now() -> Result<Self, TimestampError> {
        let elapsed = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_err(|_| TimestampError::SystemClock)?;
        let millis = i64::try_from(elapsed.as_millis()).map_err(|_| TimestampError::SystemClock)?;
        Self::from_unix_millis(millis).map_err(|_| TimestampError::SystemClock)
    }

    /// Returns the integer milliseconds since the Unix epoch.
    #[must_use]
    pub const fn unix_millis(self) -> i64 {
        self.unix_millis
    }

    /// Returns the canonical RFC 3339 string representation.
    #[must_use]
    pub fn as_rfc3339(&self) -> String {
        self.to_string()
    }
}

impl fmt::Display for Timestamp {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let days = self.unix_millis.div_euclid(MILLIS_PER_DAY);
        let time_of_day = self.unix_millis.rem_euclid(MILLIS_PER_DAY);
        let (year, month, day) = civil_from_days(days);
        let hour = time_of_day / 3_600_000;
        let minute = (time_of_day % 3_600_000) / 60_000;
        let second = (time_of_day % 60_000) / 1_000;
        let millis = time_of_day % 1_000;
        write!(
            formatter,
            "{year:04}-{month:02}-{day:02}T{hour:02}:{minute:02}:{second:02}.{millis:03}Z"
        )
    }
}

impl fmt::Debug for Timestamp {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "Timestamp({self})")
    }
}

impl FromStr for Timestamp {
    type Err = TimestampError;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        Self::parse(value)
    }
}

impl TryFrom<String> for Timestamp {
    type Error = TimestampError;

    fn try_from(value: String) -> Result<Self, Self::Error> {
        Self::parse(&value)
    }
}

impl Serialize for Timestamp {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&self.as_rfc3339())
    }
}

impl<'de> Deserialize<'de> for Timestamp {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let raw = String::deserialize(deserializer)?;
        Self::parse(&raw).map_err(D::Error::custom)
    }
}

impl JsonSchema for Timestamp {
    fn schema_name() -> Cow<'static, str> {
        "Timestamp".into()
    }

    fn schema_id() -> Cow<'static, str> {
        concat!(module_path!(), "::Timestamp").into()
    }

    fn json_schema(_generator: &mut SchemaGenerator) -> Schema {
        json_schema!({
            "type": "string",
            "format": "date-time",
            "pattern": TIMESTAMP_PATTERN,
            "description": "UTC RFC 3339 timestamp with millisecond precision and a Z suffix.",
            "examples": [TIMESTAMP_EXAMPLE],
        })
    }
}

fn parse_digits(slice: &[u8]) -> Result<i64, TimestampError> {
    let mut value: i64 = 0;
    for byte in slice {
        if !byte.is_ascii_digit() {
            return Err(TimestampError::InvalidFormat);
        }
        value = value * 10 + i64::from(byte - b'0');
    }
    Ok(value)
}

fn is_leap_year(year: i64) -> bool {
    (year % 4 == 0 && year % 100 != 0) || year % 400 == 0
}

fn days_in_month(year: i64, month: u32) -> u32 {
    match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 => {
            if is_leap_year(year) {
                29
            } else {
                28
            }
        }
        _ => 0,
    }
}

fn days_from_civil(year: i64, month: u32, day: u32) -> i64 {
    let adjusted_year = if month <= 2 { year - 1 } else { year };
    let era = if adjusted_year >= 0 {
        adjusted_year
    } else {
        adjusted_year - 399
    } / 400;
    let year_of_era = adjusted_year - era * 400;
    let shifted_month = (i64::from(month) + 9) % 12;
    let day_of_year = (153 * shifted_month + 2) / 5 + i64::from(day) - 1;
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
    era * 146_097 + day_of_era - 719_468
}

fn civil_from_days(days: i64) -> (i64, u32, u32) {
    let shifted = days + 719_468;
    let era = if shifted >= 0 {
        shifted
    } else {
        shifted - 146_096
    } / 146_097;
    let day_of_era = shifted - era * 146_097;
    let year_of_era =
        (day_of_era - day_of_era / 1_460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let year = year_of_era + era * 400;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let shifted_month = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * shifted_month + 2) / 5 + 1;
    let month = if shifted_month < 10 {
        shifted_month + 3
    } else {
        shifted_month - 9
    };
    let year = if month <= 2 { year + 1 } else { year };
    (
        year,
        u32::try_from(month).unwrap_or(1),
        u32::try_from(day).unwrap_or(1),
    )
}
