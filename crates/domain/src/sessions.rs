//! Dated ticket sessions (W04e2).
//!
//! An admission offer may carry `attributes.session_local` (`YYYY-MM-DDTHH:MM`, the venue's
//! local time; stored in `OfferAttributes::extra`). Such a ticket is valid only for that date
//! and entry time, so the schedule builder treats it as a timed entry on that date: the
//! anchor place is replaced by a copy whose `timed_entry` is the dated session, which makes
//! `earliest_start` yield nothing on any other date and the exact session start on the
//! session date. Admissions without a session keep the place's own opening/timed entry.

use chrono::{NaiveDate, NaiveDateTime};

use crate::catalog::{Offer, Place};
use crate::time::{parse_hm, parse_local};

/// The offer's dated session (local civil time), if it has a parseable one.
pub fn session_local(offer: &Offer) -> Option<NaiveDateTime> {
    offer
        .attributes
        .extra
        .get("session_local")
        .and_then(|v| v.as_str())
        .and_then(parse_local)
}

/// The anchor place to schedule for `offer`: a copy of `place` pinned to the offer's dated
/// session, or `None` when the offer has no dated session (use `place` unchanged).
pub fn session_place(place: &Place, offer: &Offer) -> Option<Place> {
    let s = session_local(offer)?;
    let mut p = place.clone();
    p.timed_entry = Some(s.format("%Y-%m-%dT%H:%M").to_string());
    Some(p)
}

/// `Err(reason)` when the offer's session date falls outside `start..=end`.
pub fn check_in_trip(
    place: &Place,
    offer: &Offer,
    start: NaiveDate,
    end: NaiveDate,
) -> Result<(), String> {
    match session_local(offer) {
        Some(s) if s.date() < start || s.date() > end => Err(format!(
            "{} ticket session {} is outside the trip dates {start} to {end}",
            place.name,
            s.format("%Y-%m-%d %H:%M")
        )),
        _ => Ok(()),
    }
}

/// Reason used when the session date is inside the trip but its entry time cannot be met.
/// `None` when the place's own timed entry already is the session time (the generic
/// timed-entry reason then applies unchanged, so those failures read as before).
pub fn unreachable_reason(place: &Place, offer: &Offer) -> Option<String> {
    let s = session_local(offer)?;
    let own = place
        .timed_entry
        .as_deref()
        .and_then(|te| parse_hm(te).or_else(|| parse_local(te).map(|l| l.time())));
    if own == Some(s.time()) {
        return None;
    }
    Some(format!(
        "{} ticket session {} cannot be reached in time (the entry time is fixed by the ticket)",
        place.name,
        s.format("%Y-%m-%d %H:%M")
    ))
}
