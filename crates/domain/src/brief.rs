//! Trip brief (wire input), field errors and normalization (TP-01, TP-02).

use chrono::NaiveDate;
use serde::{Deserialize, Serialize};

use crate::horizon::horizon_last_day;
use crate::time::DEFAULT_ZONE;

/// Destinations supported in Phase 1A.
pub const SUPPORTED_DESTINATIONS: &[&str] = &["nyc"];
/// Bound on flexible-date candidate starts (architecture: "bounded initially to 14").
pub const MAX_CANDIDATE_STARTS: usize = 14;

/// `POST /api/v1/trips` body (000 §4).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub struct TripBrief {
    pub destination: String,
    #[serde(default)]
    pub origin: Option<String>,
    #[serde(default)]
    pub local_only: bool,
    pub dates: DatesInput,
    pub party: PartyInput,
    pub budget: Budget,
    #[serde(default)]
    pub required: Vec<String>,
    #[serde(default)]
    pub preferred: Vec<String>,
    #[serde(default)]
    pub interests: Vec<String>,
}

/// Either fixed `{start,end}` or flexible `{earliest,latest,days}`; both → `conflicting_dates`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub struct DatesInput {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub start: Option<NaiveDate>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub end: Option<NaiveDate>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub earliest: Option<NaiveDate>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub latest: Option<NaiveDate>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub days: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub struct PartyInput {
    pub adults: i64,
    #[serde(default)]
    pub child_age_bands: Vec<String>,
    pub rooms: i64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub struct Budget {
    pub currency: String,
    pub minor: i64,
}

/// Stable error codes (000 §4 error envelope).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ErrorCode {
    OutsideHorizon,
    InvalidRange,
    ConflictingDates,
    UnsupportedDestination,
    MissingOrigin,
    InconsistentParty,
    InvalidBudget,
    StaleRevision,
    IdempotencyConflict,
    NotFound,
    Pending,
}

/// One field-level error: `{code, field, retryable, message}`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub struct FieldError {
    pub code: ErrorCode,
    pub field: String,
    pub retryable: bool,
    pub message: String,
}

impl FieldError {
    pub fn new(code: ErrorCode, field: &str, message: impl Into<String>) -> Self {
        FieldError {
            code,
            field: field.to_string(),
            retryable: false,
            message: message.into(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub struct NormalizedParty {
    pub adults: u32,
    pub children: u32,
    pub child_age_bands: Vec<String>,
    pub rooms: u32,
    /// adults + children: every quote must cover this many travelers.
    pub size: u32,
}

/// Brief after validation, in destination civil time.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub struct NormalizedTrip {
    pub destination: String,
    pub origin: Option<String>,
    pub local_only: bool,
    pub timezone: String,
    /// First (or earliest candidate) arrival day.
    pub start: NaiveDate,
    /// Departure day for `start` (inclusive).
    pub end: NaiveDate,
    /// Trip days, arrival and departure included.
    pub days: u32,
    /// Hotel nights (`days - 1`).
    pub nights: u32,
    /// Start days searched; one entry for fixed dates.
    pub candidate_starts: Vec<NaiveDate>,
    /// Set when a flexible window had more starts than `MAX_CANDIDATE_STARTS`.
    pub starts_truncated: bool,
    pub horizon_last_day: NaiveDate,
    pub party: NormalizedParty,
    pub budget_minor: i64,
    pub currency: String,
    pub required: Vec<String>,
    pub preferred: Vec<String>,
    pub interests: Vec<String>,
}

impl NormalizedTrip {
    pub fn requires(&self, cond: &str) -> bool {
        self.required.iter().any(|r| r == cond)
    }
    pub fn prefers(&self, cond: &str) -> bool {
        self.preferred.iter().any(|r| r == cond)
    }
    /// End date for a given start day.
    pub fn end_for(&self, start: NaiveDate) -> NaiveDate {
        start + chrono::Duration::days(i64::from(self.days) - 1)
    }
}

fn norm_list(v: &[String]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for s in v {
        let s = s.trim().to_ascii_lowercase();
        if !s.is_empty() && !out.contains(&s) {
            out.push(s);
        }
    }
    out
}

/// Validate a brief against the D01 horizon computed from `today_local` (destination date).
/// Returns every field error found, not just the first. Codes, fields and check order mirror
/// `contracts/validate.py::check_brief`: destination, origin, dates, party, budget.
pub fn validate_brief(
    b: &TripBrief,
    today_local: NaiveDate,
) -> Result<NormalizedTrip, Vec<FieldError>> {
    use ErrorCode::*;
    let mut errs = Vec::new();
    let last = horizon_last_day(today_local);

    let destination = b.destination.clone();
    if !SUPPORTED_DESTINATIONS.contains(&destination.as_str()) {
        errs.push(FieldError::new(
            UnsupportedDestination,
            "destination",
            format!("Destination '{}' is not supported yet.", b.destination),
        ));
    }

    let origin = b
        .origin
        .as_ref()
        .map(|o| o.trim().to_string())
        .filter(|o| !o.is_empty());
    if origin.is_none() && !b.local_only {
        errs.push(FieldError::new(
            MissingOrigin,
            "origin",
            "Enter an origin or choose Local-only trip.",
        ));
    }

    // Dates: fixed {start,end} or flexible {earliest,latest,days}.
    let d = &b.dates;
    let has_fixed = d.start.is_some() || d.end.is_some();
    let has_flex = d.earliest.is_some() || d.latest.is_some() || d.days.is_some();
    let mut dates: Option<(NaiveDate, u32, Vec<NaiveDate>, bool)> = None;
    if has_fixed && has_flex {
        errs.push(FieldError::new(
            ConflictingDates,
            "dates",
            "Give fixed dates or a flexible window, not both.",
        ));
    } else if !has_fixed && !has_flex {
        errs.push(FieldError::new(
            InvalidRange,
            "dates",
            "Give fixed dates or a flexible window.",
        ));
    } else {
        let (lo_f, hi_f, lo, hi) = if has_fixed {
            ("start", "end", d.start, d.end)
        } else {
            ("earliest", "latest", d.earliest, d.latest)
        };
        match (lo, hi) {
            (Some(lo), Some(hi)) => {
                let before = errs.len();
                if hi < lo {
                    errs.push(FieldError::new(
                        InvalidRange,
                        &format!("dates.{hi_f}"),
                        format!("{hi_f} is before {lo_f}."),
                    ));
                }
                if lo < today_local {
                    errs.push(FieldError::new(
                        OutsideHorizon,
                        &format!("dates.{lo_f}"),
                        format!("Trips must start on or after {today_local}."),
                    ));
                }
                if hi > last {
                    errs.push(FieldError::new(
                        OutsideHorizon,
                        &format!("dates.{hi_f}"),
                        format!("Trips must end by {last}."),
                    ));
                }
                let window = (hi - lo).num_days() + 1;
                let mut days = window;
                if has_flex && hi >= lo {
                    match d.days {
                        Some(n) if n >= 1 && n <= window => days = n,
                        _ => errs.push(FieldError::new(
                            InvalidRange,
                            "dates.days",
                            "Trip length must fit inside the window.",
                        )),
                    }
                }
                if errs.len() == before {
                    let n = days as u32;
                    let mut starts = Vec::new();
                    if has_fixed {
                        starts.push(lo);
                    } else {
                        let last_start = hi - chrono::Duration::days(i64::from(n) - 1);
                        let mut s = lo;
                        while s <= last_start {
                            starts.push(s);
                            s = s.succ_opt().expect("date in range");
                        }
                    }
                    let truncated = starts.len() > MAX_CANDIDATE_STARTS;
                    starts.truncate(MAX_CANDIDATE_STARTS);
                    dates = Some((lo, n, starts, truncated));
                }
            }
            (lo, _) => {
                let bad = if lo.is_none() { lo_f } else { hi_f };
                errs.push(FieldError::new(
                    InvalidRange,
                    &format!("dates.{bad}"),
                    "Use a calendar date YYYY-MM-DD.",
                ));
            }
        }
    }

    // Party: each room needs an adult; zero rooms only for a local-only trip.
    let p = &b.party;
    let children = p.child_age_bands.len() as i64;
    if p.adults < 1 {
        errs.push(FieldError::new(
            InconsistentParty,
            "party.adults",
            "At least one adult must travel.",
        ));
    } else if p.rooms < 0 || p.rooms > p.adults {
        errs.push(FieldError::new(
            InconsistentParty,
            "party.rooms",
            "Each room needs at least one adult.",
        ));
    } else if p.rooms == 0 && !b.local_only {
        errs.push(FieldError::new(
            InconsistentParty,
            "party.rooms",
            "A trip with an overnight stay needs at least one room.",
        ));
    }

    // Budget.
    let currency = b.budget.currency.clone();
    if b.budget.minor < 1 {
        errs.push(FieldError::new(
            InvalidBudget,
            "budget.minor",
            "Budget must be a positive amount.",
        ));
    } else if SUPPORTED_DESTINATIONS.contains(&destination.as_str()) && currency != "USD" {
        errs.push(FieldError::new(
            InvalidBudget,
            "budget.currency",
            "Use USD for this destination.",
        ));
    }

    if !errs.is_empty() {
        return Err(errs);
    }
    let (start, days, candidate_starts, starts_truncated) = dates.expect("dates validated");
    let party = NormalizedParty {
        adults: p.adults as u32,
        children: children as u32,
        child_age_bands: p.child_age_bands.clone(),
        rooms: p.rooms as u32,
        size: (p.adults + children) as u32,
    };
    Ok(NormalizedTrip {
        destination,
        origin,
        local_only: b.local_only,
        timezone: DEFAULT_ZONE.to_string(),
        start,
        end: start + chrono::Duration::days(i64::from(days) - 1),
        days,
        nights: days - 1,
        candidate_starts,
        starts_truncated,
        horizon_last_day: last,
        party,
        budget_minor: b.budget.minor,
        currency,
        required: norm_list(&b.required),
        preferred: norm_list(&b.preferred),
        interests: norm_list(&b.interests),
    })
}
