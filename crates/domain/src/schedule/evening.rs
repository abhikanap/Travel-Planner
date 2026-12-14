//! Evening timed entries (W04e1).
//!
//! The default day window ends at 20:00 (`DAY_END`). A stop with a **timed entry** (a show, a
//! night tour) may run past that default end, as long as the stop *and* the return to the
//! trip's lodging end by [`EVENING_HARD_END`] (23:00 local). The return is drawn as a buffer
//! row and a travel row (one pair per leg) after the stop.
//!
//! The extension applies only when all of these hold; otherwise the day ends where it did:
//! - the stop has a timed entry (untimed stops still end by 20:00);
//! - the day's end is the unchanged default 20:00, so a departure-day end (airport buffer and
//!   transfer) or the local-only last day (`LOCAL_LAST_DAY_END`, 18:00) still wins;
//! - the day is not the trip's last day (there is no night at the lodging after it);
//! - the combination has a lodging place and a path (≤ `paths::MAX_LEGS` legs) from the stop
//!   back to it.

use chrono::{DateTime, Duration, NaiveDate, Utc};

use super::{Ctx, DAY_END, STOP_BUFFER_MIN, earliest_start, hm};
use crate::catalog::Place;
use crate::time::{to_local, to_utc};
use crate::wire::DayRow;

/// Latest local time (hour, minute) a timed evening stop plus the return to lodging may end.
pub const EVENING_HARD_END: (u32, u32) = (23, 0);

impl<'a> Ctx<'a> {
    /// Minutes for buffer + travel along the path from `p` back to the lodging, if any.
    fn return_minutes(&self, p: &Place) -> Option<i64> {
        let lodging = self.lodging?;
        let legs = self.path(&p.id, &lodging.id)?;
        Some(
            legs.iter()
                .map(|(r, _)| r.buffer_min.unwrap_or(STOP_BUFFER_MIN) + r.minutes)
                .sum(),
        )
    }

    /// Latest end for a timed stop at `p` on `date` whose day ends at `day_end`.
    pub(super) fn timed_end_limit(
        &self,
        p: &Place,
        date: NaiveDate,
        day_end: DateTime<Utc>,
    ) -> DateTime<Utc> {
        let default_end = to_utc(date.and_time(hm(DAY_END.0, DAY_END.1)), self.tz);
        if day_end != default_end || date >= self.last_date {
            return day_end;
        }
        let Some(back) = self.return_minutes(p) else {
            return day_end;
        };
        let hard = to_utc(
            date.and_time(hm(EVENING_HARD_END.0, EVENING_HARD_END.1)),
            self.tz,
        );
        (hard - Duration::minutes(back)).max(day_end)
    }

    /// Buffer and travel rows from `from` (left at `at`) back to the lodging.
    pub(super) fn return_to_lodging(&self, from: &Place, at: DateTime<Utc>) -> Vec<DayRow> {
        let mut rows = Vec::new();
        let Some(lodging) = self.lodging else {
            return rows;
        };
        let mut t = at;
        for (r, to) in self.path(&from.id, &lodging.id).unwrap_or_default() {
            let (leg, t2) = self.leg_rows(r, to, t);
            rows.extend(leg);
            t = t2;
        }
        rows
    }

    /// Why a timed stop that cannot be placed runs too late, when that is the cause: its
    /// timed entry on one of `dates` ends after the default day end and the stop plus the
    /// return to lodging would end after [`EVENING_HARD_END`] (or no extension applies).
    pub(super) fn evening_reason(
        &self,
        p: &Place,
        dates: impl Iterator<Item = (NaiveDate, DateTime<Utc>)>,
    ) -> Option<String> {
        let dur = p.duration_min.unwrap_or(super::DEFAULT_VISIT_MIN);
        for (date, day_end) in dates {
            let Some((start, true)) = earliest_start(p, date, self.tz) else {
                continue;
            };
            let end = start + Duration::minutes(dur);
            if end <= day_end {
                continue;
            }
            let fmt = |t: DateTime<Utc>| to_local(t, self.tz).format("%H:%M").to_string();
            let back = self.return_minutes(p);
            let hard = to_utc(
                date.and_time(hm(EVENING_HARD_END.0, EVENING_HARD_END.1)),
                self.tz,
            );
            if date < self.last_date && back.is_some_and(|b| end + Duration::minutes(b) <= hard) {
                continue; // the evening limit is not what blocks this stop
            }
            let why = match back {
                _ if date >= self.last_date => "it is the trip's last day".to_string(),
                None => "no return route to the lodging is on file".to_string(),
                Some(b) => format!(
                    "with the {b}-min return to lodging the day would end at {}, after the \
                     {:02}:{:02} evening limit",
                    fmt(end + Duration::minutes(b)),
                    EVENING_HARD_END.0,
                    EVENING_HARD_END.1
                ),
            };
            return Some(format!(
                "{} cannot be visited within its opening or timed-entry window: the {} timed \
                 entry on {date} ends at {}, past the day end {}, and {why}",
                p.name,
                fmt(start),
                fmt(end),
                fmt(day_end),
            ));
        }
        None
    }
}
