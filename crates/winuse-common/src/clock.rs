//! UTC timestamps for action logs, approval tickets, observations and expiry checks.
//!
//! The project needs three things from a date library: "now" in UTC, arithmetic in whole
//! seconds, and an RFC 3339 text form. They are kept behind this one type so that no other
//! module (and no other crate of the workspace) depends on the date library directly.

use std::fmt;

use serde::de::Error as _;
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use time::format_description::well_known::Rfc3339;
use time::{Duration, OffsetDateTime, UtcOffset};

/// A point in time, always in UTC.
///
/// Serialized as an RFC 3339 string that ends in `Z` and carries 0, 3, 6 or 9 fractional
/// digits (the shortest of these that loses nothing), for example
/// `2026-12-03T05:06:07.123Z`. This is byte for byte the form the local JSON API and the
/// tool results have always used. Any RFC 3339 offset is accepted when reading.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct UtcTimestamp(OffsetDateTime);

impl UtcTimestamp {
    /// The current time.
    pub fn now() -> Self {
        Self(OffsetDateTime::now_utc())
    }

    /// The time `seconds` after the Unix epoch plus `nanoseconds` (below one second).
    /// `None` when the value is out of range.
    pub fn from_unix(seconds: i64, nanoseconds: u32) -> Option<Self> {
        if nanoseconds >= 1_000_000_000 {
            return None;
        }
        OffsetDateTime::from_unix_timestamp(seconds)
            .ok()?
            .checked_add(Duration::nanoseconds(i64::from(nanoseconds)))
            .map(Self)
    }

    /// Whole seconds since the Unix epoch.
    pub fn unix_seconds(self) -> i64 {
        self.0.unix_timestamp()
    }

    /// This time moved by `seconds` (negative values move it back).
    pub fn plus_seconds(self, seconds: i64) -> Self {
        Self(self.0.saturating_add(Duration::seconds(seconds)))
    }

    /// Whole seconds from `earlier` to `self`, rounded toward zero; negative when `earlier`
    /// is the later of the two.
    pub fn seconds_since(self, earlier: Self) -> i64 {
        (self.0 - earlier.0).whole_seconds()
    }

    /// Parse an RFC 3339 date-time with any offset.
    pub fn parse_rfc3339(text: &str) -> Option<Self> {
        OffsetDateTime::parse(text.trim(), &Rfc3339)
            .ok()
            .map(|t| Self(t.to_offset(UtcOffset::UTC)))
    }
}

impl fmt::Display for UtcTimestamp {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let t = self.0;
        write!(
            f,
            "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}",
            t.year(),
            u8::from(t.month()),
            t.day(),
            t.hour(),
            t.minute(),
            t.second()
        )?;
        let nanos = t.nanosecond();
        if nanos == 0 {
            // no fraction
        } else if nanos.is_multiple_of(1_000_000) {
            write!(f, ".{:03}", nanos / 1_000_000)?;
        } else if nanos.is_multiple_of(1_000) {
            write!(f, ".{:06}", nanos / 1_000)?;
        } else {
            write!(f, ".{nanos:09}")?;
        }
        f.write_str("Z")
    }
}

impl fmt::Debug for UtcTimestamp {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(self, f)
    }
}

impl Serialize for UtcTimestamp {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_str(self)
    }
}

impl<'de> Deserialize<'de> for UtcTimestamp {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let text = String::deserialize(deserializer)?;
        Self::parse_rfc3339(&text)
            .ok_or_else(|| D::Error::custom(format!("invalid RFC 3339 timestamp '{text}'")))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The JSON form must stay exactly what clients have always received. The expected strings
    /// were recorded from the previous implementation (chrono 0.4 `DateTime<Utc>` with serde).
    #[test]
    fn json_form_is_unchanged_rfc3339_with_0_3_6_or_9_fraction_digits() {
        let cases: [(i64, u32, &str); 12] = [
            (0, 0, "1970-01-01T00:00:00Z"),
            (1_700_000_000, 0, "2023-11-14T22:13:20Z"),
            (1_700_000_000, 123_000_000, "2023-11-14T22:13:20.123Z"),
            (1_700_000_000, 123_456_000, "2023-11-14T22:13:20.123456Z"),
            (1_700_000_000, 123_456_789, "2023-11-14T22:13:20.123456789Z"),
            (1_700_000_000, 100, "2023-11-14T22:13:20.000000100Z"),
            (1_700_000_000, 500_000_000, "2023-11-14T22:13:20.500Z"),
            (1_700_000_000, 999_999_900, "2023-11-14T22:13:20.999999900Z"),
            (951_782_400, 1_000, "2000-02-29T00:00:00.000001Z"),
            (4_102_444_799, 999_000_000, "2099-12-31T23:59:59.999Z"),
            (-1, 0, "1969-12-31T23:59:59Z"),
            (1_709_164_800, 7_000_000, "2024-02-29T00:00:00.007Z"),
        ];
        for (secs, nanos, expected) in cases {
            let ts = UtcTimestamp::from_unix(secs, nanos).unwrap();
            assert_eq!(ts.to_string(), expected);
            assert_eq!(
                serde_json::to_string(&ts).unwrap(),
                format!("\"{expected}\"")
            );
            let back: UtcTimestamp = serde_json::from_str(&format!("\"{expected}\"")).unwrap();
            assert_eq!(back, ts, "{expected} must round-trip");
            assert_eq!(back.unix_seconds(), secs);
        }
    }

    #[test]
    fn reads_any_rfc3339_offset_and_rejects_garbage() {
        let utc = UtcTimestamp::parse_rfc3339("2026-12-03T05:06:07Z").unwrap();
        assert_eq!(utc.unix_seconds(), 1_796_274_367);
        assert_eq!(
            UtcTimestamp::parse_rfc3339("2026-12-03T00:06:07-05:00").unwrap(),
            utc
        );
        assert_eq!(
            UtcTimestamp::parse_rfc3339("2026-12-03T05:06:07.5Z").unwrap(),
            UtcTimestamp::from_unix(1_796_274_367, 500_000_000).unwrap()
        );
        // A timestamp written with a different number of fraction digits is still read.
        assert_eq!(
            UtcTimestamp::parse_rfc3339("2026-12-03T05:06:07.1234567Z").unwrap(),
            UtcTimestamp::from_unix(1_796_274_367, 123_456_700).unwrap()
        );
        for bad in [
            "",
            "yesterday",
            "2026-12-03",
            "2026-12-03T05:06:07",
            "1796274367",
        ] {
            assert!(UtcTimestamp::parse_rfc3339(bad).is_none(), "'{bad}'");
            assert!(serde_json::from_str::<UtcTimestamp>(&format!("\"{bad}\"")).is_err());
        }
        assert!(serde_json::from_str::<UtcTimestamp>("1796274367").is_err());
        assert!(UtcTimestamp::from_unix(0, 1_000_000_000).is_none());
    }

    #[test]
    fn arithmetic_and_ordering_work_in_whole_seconds() {
        let base = UtcTimestamp::from_unix(1_700_000_000, 900_000_000).unwrap();
        let later = base.plus_seconds(90);
        assert!(later > base);
        assert_eq!(later.unix_seconds(), 1_700_000_090);
        assert_eq!(later.seconds_since(base), 90);
        assert_eq!(base.seconds_since(later), -90);
        // Differences are rounded toward zero, like the pairing-code and observation-age checks expect.
        let almost = UtcTimestamp::from_unix(1_700_000_002, 100_000_000).unwrap();
        assert_eq!(almost.seconds_since(base), 1);
        assert_eq!(base.seconds_since(almost), -1);
        assert_eq!(base.plus_seconds(-1_700_000_000).unix_seconds(), 0);

        let now = UtcTimestamp::now();
        assert!(now.unix_seconds() > 1_700_000_000);
        assert!(now.plus_seconds(15) > now);
        assert!((0..=1).contains(&UtcTimestamp::now().seconds_since(now)));
    }
}
