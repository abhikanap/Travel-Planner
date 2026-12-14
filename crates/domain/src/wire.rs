//! Result wire shapes (000 §4): Variant, CostLine, DayRow, MissingLabel, ...

use chrono::{DateTime, Duration, NaiveDateTime, Utc};
use chrono_tz::Tz;
use serde::{Deserialize, Serialize};

use crate::catalog::{OfferKind, PriceLabel};
use crate::time::{fmt_local, fmt_utc, to_local, to_utc};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Label {
    Value,
    Balanced,
    FlexibleComfort,
    InterestLed,
}

impl Label {
    /// Stable label order.
    pub const ALL: [Label; 4] = [
        Label::Value,
        Label::Balanced,
        Label::FlexibleComfort,
        Label::InterestLed,
    ];
    pub fn as_str(self) -> &'static str {
        match self {
            Label::Value => "value",
            Label::Balanced => "balanced",
            Label::FlexibleComfort => "flexible_comfort",
            Label::InterestLed => "interest_led",
        }
    }
    pub fn display(self) -> &'static str {
        match self {
            Label::Value => "Value",
            Label::Balanced => "Balanced",
            Label::FlexibleComfort => "Flexible/Comfort",
            Label::InterestLed => "Interest-led",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MissingReason {
    /// Qualifying distinct candidates exist but all exceed the cash cap.
    OverCap,
    /// No feasible combination (schedule or offer pool cannot be built).
    Infeasible,
    /// Candidates were removed because required evidence is unknown.
    InsufficientEvidence,
    /// Every qualifying candidate duplicates an earlier label's offers and stops.
    NoDistinctChoice,
    /// Flexible/Comfort: no refundable lodging with supported cancellation terms.
    NoRefundableLodging,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub struct MissingLabel {
    pub label: Label,
    pub reason_code: MissingReason,
    pub reason: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub struct CostLine {
    pub line_id: String,
    pub offer_id: String,
    #[serde(rename = "type")]
    pub line_type: OfferKind,
    pub title: String,
    pub party_total_minor: i64,
    pub currency: String,
    pub price_label: PriceLabel,
    pub checked_at: DateTime<Utc>,
    pub expires_at: Option<DateTime<Utc>>,
    pub local_zone: String,
    pub supplier_url: Option<String>,
    pub included_in_cash: bool,
    pub parent_line_id: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RowKind {
    Visit,
    Meal,
    Travel,
    Buffer,
    Rest,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub struct DayRow {
    /// `YYYY-MM-DDTHH:MM` civil time in `timezone`.
    pub start_local: String,
    pub end_local: String,
    pub timezone: String,
    pub start_utc: DateTime<Utc>,
    pub end_utc: DateTime<Utc>,
    /// Derived from the UTC instants (correct across DST).
    pub duration_min: i64,
    pub kind: RowKind,
    pub title: String,
    pub ref_id: Option<String>,
    pub source_id: Option<String>,
    pub maps_url: Option<String>,
}

impl DayRow {
    /// Row from a UTC start plus elapsed minutes.
    pub fn from_start(
        start_utc: DateTime<Utc>,
        minutes: i64,
        tz: Tz,
        kind: RowKind,
        title: impl Into<String>,
    ) -> DayRow {
        let end_utc = start_utc + Duration::minutes(minutes);
        DayRow::from_instants(start_utc, end_utc, tz, kind, title)
    }

    /// Row from two civil times; the duration comes from the resolved instants.
    pub fn from_local(
        start: NaiveDateTime,
        end: NaiveDateTime,
        tz: Tz,
        kind: RowKind,
        title: impl Into<String>,
    ) -> DayRow {
        DayRow::from_instants(to_utc(start, tz), to_utc(end, tz), tz, kind, title)
    }

    pub fn from_instants(
        start_utc: DateTime<Utc>,
        end_utc: DateTime<Utc>,
        tz: Tz,
        kind: RowKind,
        title: impl Into<String>,
    ) -> DayRow {
        DayRow {
            start_local: fmt_local(to_local(start_utc, tz)),
            end_local: fmt_local(to_local(end_utc, tz)),
            timezone: tz.name().to_string(),
            start_utc,
            end_utc,
            duration_min: (end_utc - start_utc).num_minutes(),
            kind,
            title: title.into(),
            ref_id: None,
            source_id: None,
            maps_url: None,
        }
    }

    pub fn with_refs(
        mut self,
        ref_id: Option<String>,
        source_id: Option<String>,
        maps_url: Option<String>,
    ) -> DayRow {
        self.ref_id = ref_id;
        self.source_id = source_id;
        self.maps_url = maps_url;
        self
    }

    /// UTC instants formatted as RFC 3339 `Z` strings (for logs/tables).
    pub fn utc_span(&self) -> String {
        format!("{}/{}", fmt_utc(self.start_utc), fmt_utc(self.end_utc))
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub struct DayPlan {
    pub date: chrono::NaiveDate,
    /// Borough of the day's first stop (contract requires a value).
    pub borough: String,
    pub rows: Vec<DayRow>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub struct Tradeoff {
    pub key: String,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub struct Exclusion {
    pub item_id: String,
    pub reason: String,
    /// e.g. `required_evidence_missing`, `required_condition_unmet`, `over_occupancy`, `quote_expired`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason_code: Option<String>,
}

/// Result warning `{code, message, item_id?}` (contract `warning`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub struct Warning {
    pub code: String,
    pub message: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub item_id: Option<String>,
}

impl Warning {
    pub fn new(code: &str, message: impl Into<String>) -> Self {
        Warning {
            code: code.into(),
            message: message.into(),
            item_id: None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub struct Variant {
    pub variant_id: String,
    pub label: Label,
    pub rank: u32,
    pub cash_total_minor: i64,
    pub holds_total_minor: i64,
    pub currency: String,
    pub offer_ids: Vec<String>,
    pub stop_ids: Vec<String>,
    pub cost_lines: Vec<CostLine>,
    pub days: Vec<DayPlan>,
    pub tradeoffs: Vec<Tradeoff>,
    pub exclusions: Vec<Exclusion>,
    /// True when a model ranking for this label was rejected and Rust's own order was used.
    pub fallback: bool,
}

/// `https://www.google.com/maps/search/?api=1&query=<urlencoded>`.
pub fn maps_url(query: &str) -> String {
    let mut enc = String::new();
    for b in query.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                enc.push(b as char)
            }
            _ => enc.push_str(&format!("%{b:02X}")),
        }
    }
    format!("https://www.google.com/maps/search/?api=1&query={enc}")
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn maps_url_encodes() {
        assert_eq!(
            maps_url("Main Museum, 5th Ave & 82nd St"),
            "https://www.google.com/maps/search/?api=1&query=Main%20Museum%2C%205th%20Ave%20%26%2082nd%20St"
        );
    }
    #[test]
    fn label_serde() {
        assert_eq!(
            serde_json::to_string(&Label::FlexibleComfort).unwrap(),
            "\"flexible_comfort\""
        );
        assert_eq!(
            serde_json::to_string(&Label::InterestLed).unwrap(),
            "\"interest_led\""
        );
        assert_eq!(
            serde_json::to_string(&MissingReason::OverCap).unwrap(),
            "\"over_cap\""
        );
    }
}
