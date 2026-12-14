//! Civil-time helpers: parse fixture local times and resolve them in an IANA zone.

use chrono::{DateTime, Duration, NaiveDate, NaiveDateTime, NaiveTime, TimeZone, Utc};
use chrono_tz::Tz;

pub const DEFAULT_ZONE: &str = "America/New_York";

/// Parse an IANA zone name; falls back to New York for unknown names.
pub fn zone(name: &str) -> Tz {
    name.parse::<Tz>().unwrap_or(chrono_tz::America::New_York)
}

/// Parse `YYYY-MM-DDTHH:MM` (optionally `:SS`, or a space separator).
pub fn parse_local(s: &str) -> Option<NaiveDateTime> {
    let s = s.trim();
    for fmt in [
        "%Y-%m-%dT%H:%M",
        "%Y-%m-%dT%H:%M:%S",
        "%Y-%m-%d %H:%M",
        "%Y-%m-%d %H:%M:%S",
    ] {
        if let Ok(v) = NaiveDateTime::parse_from_str(s, fmt) {
            return Some(v);
        }
    }
    None
}

/// Parse `HH:MM` (or `HH:MM:SS`).
pub fn parse_hm(s: &str) -> Option<NaiveTime> {
    let s = s.trim();
    NaiveTime::parse_from_str(s, "%H:%M")
        .or_else(|_| NaiveTime::parse_from_str(s, "%H:%M:%S"))
        .ok()
}

/// Parse either a bare `HH:MM` (applied to `date`) or a full local datetime.
pub fn parse_time_on(s: &str, date: NaiveDate) -> Option<NaiveDateTime> {
    parse_local(s).or_else(|| parse_hm(s).map(|t| date.and_time(t)))
}

/// Resolve a civil time to a UTC instant. Folds take the earlier instant; a time in a
/// spring-forward gap is moved forward by the gap (e.g. 02:30 → 03:30 in New York).
pub fn to_utc(local: NaiveDateTime, tz: Tz) -> DateTime<Utc> {
    match tz.from_local_datetime(&local).earliest() {
        Some(dt) => dt.with_timezone(&Utc),
        None => {
            let shifted = local + Duration::hours(1);
            tz.from_local_datetime(&shifted)
                .earliest()
                .map(|d| d.with_timezone(&Utc))
                .unwrap_or_else(|| Utc.from_utc_datetime(&local))
        }
    }
}

/// UTC instant → civil time in `tz`.
pub fn to_local(utc: DateTime<Utc>, tz: Tz) -> NaiveDateTime {
    utc.with_timezone(&tz).naive_local()
}

/// Format a civil time as `YYYY-MM-DDTHH:MM`.
pub fn fmt_local(t: NaiveDateTime) -> String {
    t.format("%Y-%m-%dT%H:%M").to_string()
}

/// Format a UTC instant as RFC 3339 with `Z`.
pub fn fmt_utc(t: DateTime<Utc>) -> String {
    t.format("%Y-%m-%dT%H:%M:%SZ").to_string()
}
