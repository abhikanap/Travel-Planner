//! Leg eligibility (TP-04, W04b): route availability and step-free legs.
//!
//! Rules (000 §4 "W04b decision merged"):
//! - A route with `available: false` is never used, for any trip.
//! - When the traveler *requires* `step_free`, only routes with `step_free == Some(true)`
//!   qualify; unknown (`None`) is not a guarantee and does not qualify.
//! - The first stop of a day is approached from a non-POI place (lodging, terminal,
//!   airport). If the catalog lists such approach legs into the stop, at least one must
//!   qualify. If the only qualifying-in-principle (step-free) approach is unavailable, the
//!   stop is blocked with `accessible_leg_unavailable` naming that route and the place.
//! - When step-free is only *preferred*, a non-step-free approach is used and recorded as a
//!   trade-off.
//!
//! Schedule failures are carried as strings; a blocking failure is encoded with
//! [`crate::blocking::Blocking`] so the planner can recover the reason code and ref IDs.

use std::fmt;

use crate::brief::NormalizedTrip;
use crate::catalog::{Catalog, Place, Route};
use crate::wire::{DayRow, RowKind, Tradeoff};

pub const ACCESSIBLE_LEG_UNAVAILABLE: &str = "accessible_leg_unavailable";
const STEP_FREE: &str = "step_free";

/// Does `r` qualify as a leg for this trip?
pub fn leg_qualifies(r: &Route, trip: &NormalizedTrip) -> bool {
    r.available && (!trip.requires(STEP_FREE) || r.step_free == Some(true))
}

pub use crate::blocking::Blocking;

/// Recover an `accessible_leg_unavailable` [`Blocking`] from a schedule failure string.
pub fn parse_blocking(s: &str) -> Option<Blocking> {
    Blocking::decode(s).filter(|b| b.reason_code == ACCESSIBLE_LEG_UNAVAILABLE)
}

/// Why a day's first stop cannot be approached.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ApproachError {
    /// Step-free required; the only step-free approach exists but is unavailable.
    AccessibleLegUnavailable(Blocking),
    /// Step-free required; no approach leg is known to be step-free.
    NoStepFreeLeg { place: String },
    /// Every approach leg is unavailable.
    NoAvailableLeg { place: String },
}

impl fmt::Display for ApproachError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ApproachError::AccessibleLegUnavailable(b) => b.fmt(f),
            ApproachError::NoStepFreeLeg { place } => {
                write!(f, "No step-free leg reaches {place}")
            }
            ApproachError::NoAvailableLeg { place } => {
                write!(f, "No available leg reaches {place}")
            }
        }
    }
}

/// Approach legs into `p` from non-POI places (lodging, terminal, airport), sorted by id.
fn approach_legs<'a>(cat: &'a Catalog, p: &Place) -> Vec<&'a Route> {
    let mut rs: Vec<&Route> = cat
        .routes
        .iter()
        .filter(|r| r.to_place == p.id)
        .filter(|r| cat.place(&r.from_place).is_some_and(|f| !f.is_poi()))
        .collect();
    rs.sort_by(|a, b| a.minutes.cmp(&b.minutes).then(a.id.cmp(&b.id)));
    rs
}

/// Check the approach to `p` as a day's first stop. `Ok(None)`: no approach legs on file,
/// so no constraint. `Ok(Some(r))`: the fastest qualifying approach.
pub fn approach<'a>(
    cat: &'a Catalog,
    trip: &NormalizedTrip,
    p: &Place,
) -> Result<Option<&'a Route>, ApproachError> {
    let legs = approach_legs(cat, p);
    if legs.is_empty() {
        return Ok(None);
    }
    if let Some(r) = legs.iter().copied().find(|r| leg_qualifies(r, trip)) {
        return Ok(Some(r));
    }
    if !legs.iter().any(|r| r.available) {
        return Err(ApproachError::NoAvailableLeg {
            place: p.name.clone(),
        });
    }
    // Step-free required and no available step-free leg.
    if let Some(r) = legs
        .iter()
        .find(|r| !r.available && r.step_free == Some(true))
    {
        let reason = r
            .unavailable_reason
            .clone()
            .unwrap_or_else(|| "no reason given".into());
        let others: Vec<&str> = legs
            .iter()
            .filter(|x| x.available)
            .map(|x| x.id.as_str())
            .collect();
        return Err(ApproachError::AccessibleLegUnavailable(Blocking {
            reason_code: ACCESSIBLE_LEG_UNAVAILABLE.into(),
            ref_ids: vec![r.id.clone(), p.id.clone()],
            message: format!(
                "{} is open, but its only step-free connection ({}) is unavailable: {}. \
                 Other legs ({}) are not step-free.",
                p.name,
                r.id,
                reason,
                others.join(", ")
            ),
        }));
    }
    Err(ApproachError::NoStepFreeLeg {
        place: p.name.clone(),
    })
}

/// Trade-offs for step-free *preferred* (not required): a day's first stop approached only
/// by a leg that is not known to be step-free.
pub fn approach_tradeoffs<'r>(
    cat: &Catalog,
    trip: &NormalizedTrip,
    days: impl IntoIterator<Item = &'r [DayRow]>,
) -> Vec<Tradeoff> {
    if !trip.prefers(STEP_FREE) || trip.requires(STEP_FREE) {
        return Vec::new();
    }
    let mut out = Vec::new();
    for rows in days {
        let first = rows
            .iter()
            .filter(|r| matches!(r.kind, RowKind::Visit | RowKind::Meal))
            .min_by_key(|r| r.start_utc)
            .and_then(|r| r.ref_id.as_deref())
            .and_then(|id| cat.place(id));
        let Some(p) = first else { continue };
        let Ok(Some(r)) = approach(cat, trip, p) else {
            continue;
        };
        if r.step_free == Some(true) {
            continue;
        }
        let blocked = approach_legs(cat, p)
            .into_iter()
            .find(|x| !x.available && x.step_free == Some(true));
        let text = match blocked {
            Some(b) => format!(
                "Step-free connection {} to {} is unavailable ({}); using {}, which is not step-free.",
                b.id,
                p.name,
                b.unavailable_reason.as_deref().unwrap_or("no reason given"),
                r.id
            ),
            None => format!("Leg {} to {} is not known to be step-free.", r.id, p.name),
        };
        out.push(Tradeoff {
            key: STEP_FREE.into(),
            text,
        });
    }
    out
}
