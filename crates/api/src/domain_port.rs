//! Seam to `tp_domain` (000 §2): brief validation and deterministic policy answers.
//!
//! [`validate_brief`] deserializes the body into `tp_domain::TripBrief` and calls
//! `tp_domain::validate_brief`. A body too malformed to deserialize (e.g. `"2027-02-30"` or a
//! string where a number belongs) is checked by [`fallback_check`], a JSON-level mirror of
//! `contracts/validate.py::check_brief`, so it still gets the contract's semantic codes.
//! [`PolicyEngine`] wraps the `tp_domain::Catalog` loaded once at startup.

use std::path::Path;

use anyhow::Context;
use chrono::{Datelike, NaiveDate};
use serde_json::{Value, json};

use crate::error::ErrorItem;

/// D01: last day of the second quarter following today's quarter.
pub fn horizon_last_day(today: NaiveDate) -> NaiveDate {
    let q = (today.month0() / 3) as i32 + 2;
    let year = today.year() + q / 4;
    let end_month = (q % 4) * 3 + 3;
    let next_first = if end_month == 12 {
        NaiveDate::from_ymd_opt(year + 1, 1, 1)
    } else {
        NaiveDate::from_ymd_opt(year, end_month as u32 + 1, 1)
    }
    .expect("valid date");
    next_first.pred_opt().expect("valid date")
}

fn err(code: &'static str, field: &str, msg: impl Into<String>) -> ErrorItem {
    ErrorItem::new(code, Some(field), msg)
}

fn date(v: Option<&Value>) -> Option<NaiveDate> {
    v.and_then(Value::as_str)
        .and_then(|s| NaiveDate::parse_from_str(s, "%Y-%m-%d").ok())
}

/// JSON-level semantic brief checks in the order destination, origin, dates, party, budget.
/// `Ok(())` = accepted; otherwise every field error found.
pub fn fallback_check(brief: &Value, today: NaiveDate) -> Result<(), Vec<ErrorItem>> {
    let mut errors = Vec::new();
    let last = horizon_last_day(today);
    let dest = brief.get("destination").and_then(Value::as_str);
    if dest != Some("nyc") {
        errors.push(err(
            "unsupported_destination",
            "destination",
            format!("Destination {:?} is not supported yet.", dest.unwrap_or("")),
        ));
    }
    let local_only = brief
        .get("local_only")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let origin = brief.get("origin").and_then(Value::as_str).unwrap_or("");
    if !local_only && origin.is_empty() {
        errors.push(err(
            "missing_origin",
            "origin",
            "Enter an origin or choose Local-only trip.",
        ));
    }

    let empty = serde_json::Map::new();
    let dates = brief
        .get("dates")
        .and_then(Value::as_object)
        .unwrap_or(&empty);
    let has_fixed = dates.contains_key("start") || dates.contains_key("end");
    let has_flex = ["earliest", "latest", "days"]
        .iter()
        .any(|k| dates.contains_key(*k));
    if has_fixed && has_flex {
        errors.push(err(
            "conflicting_dates",
            "dates",
            "Give fixed dates or a flexible window, not both.",
        ));
    } else if !has_fixed && !has_flex {
        errors.push(err(
            "invalid_range",
            "dates",
            "Give fixed dates or a flexible window.",
        ));
    } else {
        let (lo_f, hi_f) = if has_fixed {
            ("start", "end")
        } else {
            ("earliest", "latest")
        };
        match (date(dates.get(lo_f)), date(dates.get(hi_f))) {
            (Some(lo), Some(hi)) => {
                if hi < lo {
                    errors.push(err(
                        "invalid_range",
                        &format!("dates.{hi_f}"),
                        format!("{hi_f} is before {lo_f}."),
                    ));
                }
                if lo < today {
                    errors.push(err(
                        "outside_horizon",
                        &format!("dates.{lo_f}"),
                        format!("Trips must start on or after {today}."),
                    ));
                }
                if hi > last {
                    errors.push(err(
                        "outside_horizon",
                        &format!("dates.{hi_f}"),
                        format!("Trips must end by {last}."),
                    ));
                }
                if has_flex && hi >= lo {
                    let span = (hi - lo).num_days() + 1;
                    let ok = dates
                        .get("days")
                        .and_then(Value::as_i64)
                        .is_some_and(|d| d >= 1 && d <= span);
                    if !ok {
                        errors.push(err(
                            "invalid_range",
                            "dates.days",
                            "Trip length must fit inside the window.",
                        ));
                    }
                }
            }
            (lo, _) => {
                let bad = if lo.is_none() { lo_f } else { hi_f };
                errors.push(err(
                    "invalid_range",
                    &format!("dates.{bad}"),
                    "Use a calendar date YYYY-MM-DD.",
                ));
            }
        }
    }

    let party = brief
        .get("party")
        .and_then(Value::as_object)
        .unwrap_or(&empty);
    let adults = party.get("adults").and_then(Value::as_i64);
    let rooms = party.get("rooms").and_then(Value::as_i64);
    match (adults, rooms) {
        (None, _) | (Some(i64::MIN..=0), _) => errors.push(err(
            "inconsistent_party",
            "party.adults",
            "At least one adult must travel.",
        )),
        (Some(a), r) if r.is_none_or(|r| r < 0 || r > a) => errors.push(err(
            "inconsistent_party",
            "party.rooms",
            "Each room needs at least one adult.",
        )),
        (_, Some(0)) if !local_only => errors.push(err(
            "inconsistent_party",
            "party.rooms",
            "A trip with an overnight stay needs at least one room.",
        )),
        _ => {}
    }

    let budget = brief
        .get("budget")
        .and_then(Value::as_object)
        .unwrap_or(&empty);
    match budget.get("minor").and_then(Value::as_i64) {
        Some(m) if m >= 1 => {
            if dest == Some("nyc") && budget.get("currency").and_then(Value::as_str) != Some("USD")
            {
                errors.push(err(
                    "invalid_budget",
                    "budget.currency",
                    "Use USD for this destination.",
                ));
            }
        }
        _ => errors.push(err(
            "invalid_budget",
            "budget.minor",
            "Budget must be a positive amount.",
        )),
    }
    if errors.is_empty() {
        Ok(())
    } else {
        Err(errors)
    }
}

fn code_str(c: tp_domain::ErrorCode) -> &'static str {
    use tp_domain::ErrorCode::*;
    match c {
        OutsideHorizon => "outside_horizon",
        InvalidRange => "invalid_range",
        ConflictingDates => "conflicting_dates",
        UnsupportedDestination => "unsupported_destination",
        MissingOrigin => "missing_origin",
        InconsistentParty => "inconsistent_party",
        InvalidBudget => "invalid_budget",
        StaleRevision => "stale_revision",
        IdempotencyConflict => "idempotency_conflict",
        NotFound => "not_found",
        Pending => "pending",
    }
}

/// Semantic brief checks via `tp_domain::validate_brief` (fallback for undeserializable bodies).
pub fn validate_brief(brief: &Value, today: NaiveDate) -> Result<(), Vec<ErrorItem>> {
    match serde_json::from_value::<tp_domain::TripBrief>(brief.clone()) {
        Ok(b) => tp_domain::validate_brief(&b, today)
            .map(|_| ())
            .map_err(|errs| {
                errs.into_iter()
                    .map(|e| ErrorItem {
                        code: code_str(e.code),
                        field: Some(e.field),
                        retryable: e.retryable,
                        message: Some(e.message),
                        retry_after_ms: None,
                    })
                    .collect()
            }),
        Err(_) => fallback_check(brief, today),
    }
}

/// The fixture catalog (`TP_FIXTURES_DIR`), loaded once at startup.
pub struct PolicyEngine {
    catalog: tp_domain::Catalog,
}

impl PolicyEngine {
    pub fn load(dir: &Path) -> anyhow::Result<PolicyEngine> {
        let catalog = tp_domain::Catalog::load(dir)
            .with_context(|| format!("load catalog {}", dir.display()))?;
        Ok(PolicyEngine { catalog })
    }

    /// Answer a schema-checked PolicyQuestion as a PolicyAnswer JSON object.
    pub fn answer(&self, q: &Value) -> Value {
        let question = tp_domain::PolicyQuestion {
            offer_id: q
                .get("offer_id")
                .and_then(Value::as_str)
                .map(str::to_string),
            offer_version: q
                .get("offer_version")
                .and_then(Value::as_u64)
                .map(|v| v as u32),
            question: q
                .get("question")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_string(),
            scenario_time_local: q
                .get("scenario_time_local")
                .and_then(Value::as_str)
                .map(str::to_string),
            scenario_zone: q
                .get("scenario_zone")
                .and_then(Value::as_str)
                .map(str::to_string),
        };
        let a = tp_domain::answer_policy(&self.catalog, &question);
        serde_json::to_value(a).unwrap_or_else(|_| json!({}))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn horizon_matches_domain() {
        let d0 = NaiveDate::from_ymd_opt(2026, 12, 13).unwrap();
        assert_eq!(horizon_last_day(d0), tp_domain::horizon_last_day(d0));
        let d = |s| NaiveDate::parse_from_str(s, "%Y-%m-%d").unwrap();
        assert_eq!(horizon_last_day(d("2026-12-13")), d("2027-06-30"));
        assert_eq!(horizon_last_day(d("2027-02-01")), d("2027-09-30"));
        assert_eq!(horizon_last_day(d("2027-08-01")), d("2028-03-31"));
    }
}
