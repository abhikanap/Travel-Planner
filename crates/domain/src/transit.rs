//! Fixed-timetable crossings (W04a): ferry legs with `departures_local` and
//! `boarding_buffer_min`.
//!
//! Rule: a leg on a route with scheduled departures waits for the next departure that leaves
//! at least `boarding_buffer_min` after the traveler reaches the terminal; the travel row
//! starts at the departure time and a boarding-buffer row precedes it. When no departure
//! remains the combination is infeasible with `departure_buffer_missed`; the return crossing
//! is never dropped silently.
//!
//! A stop is "across" a crossing when a scheduled route `out` ends at a terminal that has an
//! access route to the stop. The day then gets the outbound crossing before that stop and
//! the return crossing (if the far terminal has a scheduled route back) after the day's last
//! stop. The access legs next to a crossing carry no generic stop buffer: the boarding buffer
//! is the slack. The near-side leg from the lodging is not modelled; the day starts at the
//! near terminal.

use chrono::{DateTime, Duration, NaiveDate, Utc};
use chrono_tz::Tz;

use crate::brief::NormalizedTrip;
use crate::catalog::{Catalog, Place, Route};
use crate::time::{parse_time_on, to_local, to_utc};
use crate::wire::{DayRow, RowKind, Tradeoff, maps_url};

/// Reason code for a missed scheduled departure (000 §3 proposed codes).
pub const DEPARTURE_BUFFER_MISSED: &str = "departure_buffer_missed";

pub use crate::blocking::Blocking;

/// The routes that connect a stop across a scheduled crossing.
#[derive(Debug, Clone, Copy)]
pub struct Crossing<'a> {
    /// Scheduled route from the near terminal to the far terminal.
    pub out: &'a Route,
    /// Far terminal → stop.
    pub access_in: &'a Route,
    /// Scheduled route back, if the far terminal has one.
    pub ret: Option<&'a Route>,
}

impl Crossing<'_> {
    pub fn far_terminal(&self) -> &str {
        &self.out.to_place
    }
}

/// The end of `r` that is not `from` (access routes may be listed in either direction).
fn other_end<'r>(r: &'r Route, from: &str) -> &'r str {
    if r.from_place == from {
        &r.to_place
    } else {
        &r.from_place
    }
}

fn mode_name(mode: &str) -> &str {
    match mode {
        "subway" => "train",
        "air" => "flight",
        other => other,
    }
}

fn hm(t: DateTime<Utc>, tz: Tz) -> String {
    to_local(t, tz).format("%H:%M").to_string()
}

/// Scheduled departures of `r` on `date`, ascending.
pub fn departures_on(r: &Route, date: NaiveDate, tz: Tz) -> Vec<DateTime<Utc>> {
    let mut v: Vec<DateTime<Utc>> = r
        .departures_local
        .iter()
        .filter_map(|s| parse_time_on(s, date))
        .filter(|lt| lt.date() == date)
        .map(|lt| to_utc(lt, tz))
        .collect();
    v.sort();
    v
}

/// Next departure of `r` on `date` that leaves at least `boarding_buffer_min` after
/// `arrival` at the terminal. Arriving exactly at departure − buffer boards that departure.
pub fn next_departure(
    r: &Route,
    date: NaiveDate,
    arrival: DateTime<Utc>,
    tz: Tz,
) -> Option<DateTime<Utc>> {
    let buffer = Duration::minutes(r.boarding_buffer_min.unwrap_or(0));
    departures_on(r, date, tz)
        .into_iter()
        .find(|d| *d - buffer >= arrival)
}

fn is_scheduled(r: &Route) -> bool {
    r.available && !r.departures_local.is_empty()
}

/// Best available unscheduled route `from → to` (exact direction first, then reversed).
fn access_route<'a>(
    cat: &'a Catalog,
    trip: &NormalizedTrip,
    from: &str,
    to: &str,
) -> Option<&'a Route> {
    let need_step_free = trip.requires("step_free");
    let pick = |exact: bool| {
        cat.routes
            .iter()
            .filter(|r| r.available && r.departures_local.is_empty())
            .filter(|r| !need_step_free || r.step_free == Some(true))
            .filter(|r| {
                if exact {
                    r.from_place == from && r.to_place == to
                } else {
                    r.from_place == to && r.to_place == from
                }
            })
            .min_by(|a, b| a.minutes.cmp(&b.minutes).then(a.id.cmp(&b.id)))
    };
    pick(true).or_else(|| pick(false))
}

/// The crossing that reaches `place`, if the place sits behind a scheduled route.
pub fn crossing_into<'a>(
    cat: &'a Catalog,
    trip: &NormalizedTrip,
    place: &Place,
) -> Option<Crossing<'a>> {
    let mut outs: Vec<&Route> = cat.routes.iter().filter(|r| is_scheduled(r)).collect();
    outs.sort_by(|a, b| a.id.cmp(&b.id));
    outs.into_iter().find_map(|out| {
        if out.to_place == place.id || out.from_place == place.id {
            return None;
        }
        let access_in = access_route(cat, trip, &out.to_place, &place.id)?;
        let ret = cat
            .routes
            .iter()
            .filter(|r| is_scheduled(r))
            .filter(|r| r.from_place == out.to_place && r.to_place == out.from_place)
            .min_by(|a, b| a.id.cmp(&b.id));
        Some(Crossing {
            out,
            access_in,
            ret,
        })
    })
}

fn place_name(cat: &Catalog, id: &str) -> String {
    cat.place(id)
        .map(|p| p.name.clone())
        .unwrap_or_else(|| id.to_string())
}

fn travel_row(cat: &Catalog, r: &Route, start: DateTime<Utc>, to: &str, tz: Tz) -> DayRow {
    let to_place = cat.place(to);
    let name = place_name(cat, to);
    DayRow::from_start(
        start,
        r.minutes,
        tz,
        RowKind::Travel,
        format!("Travel leg · {} to {name}", mode_name(&r.mode)),
    )
    .with_refs(
        Some(r.id.clone()),
        r.source_id.clone(),
        to_place.map(|p| maps_url(p.maps_query.as_deref().unwrap_or(&p.name))),
    )
}

fn boarding_row(cat: &Catalog, r: &Route, dep: DateTime<Utc>, tz: Tz) -> Option<DayRow> {
    let b = r.boarding_buffer_min.unwrap_or(0);
    (b > 0).then(|| {
        DayRow::from_start(
            dep - Duration::minutes(b),
            b,
            tz,
            RowKind::Buffer,
            format!(
                "Buffer · board the {} {} at {}",
                hm(dep, tz),
                mode_name(&r.mode),
                place_name(cat, &r.from_place)
            ),
        )
    })
}

/// Outbound rows before the first stop across `c` on `date`. The traveler can be at the near
/// terminal from `ready`; picks the latest departure that still reaches the stop by
/// `stop_earliest`, else the first departure after `ready`. Returns the rows and the instant
/// the traveler reaches the stop, or `None` when no departure remains that day.
pub fn outbound_rows(
    cat: &Catalog,
    c: &Crossing<'_>,
    date: NaiveDate,
    ready: DateTime<Utc>,
    stop_earliest: Option<DateTime<Utc>>,
    tz: Tz,
) -> Option<(Vec<DayRow>, DateTime<Utc>)> {
    let buffer = Duration::minutes(c.out.boarding_buffer_min.unwrap_or(0));
    let ride = Duration::minutes(c.out.minutes + c.access_in.minutes);
    let usable: Vec<DateTime<Utc>> = departures_on(c.out, date, tz)
        .into_iter()
        .filter(|d| *d - buffer >= ready)
        .collect();
    let dep = stop_earliest
        .and_then(|e| usable.iter().rev().find(|d| **d + ride <= e).copied())
        .or_else(|| usable.first().copied())?;
    let mut rows: Vec<DayRow> = boarding_row(cat, c.out, dep, tz).into_iter().collect();
    rows.push(travel_row(cat, c.out, dep, &c.out.to_place, tz));
    let landed = dep + Duration::minutes(c.out.minutes);
    if c.access_in.minutes > 0 {
        let stop = other_end(c.access_in, c.far_terminal());
        rows.push(travel_row(cat, c.access_in, landed, stop, tz));
    }
    Some((rows, landed + Duration::minutes(c.access_in.minutes)))
}

/// Append the return crossing after the day's last stop `stop` (the place of the last row
/// with a place reference; the day's cursor is `cursor`, later than that row's end only for a
/// placeless rest row). When keeping that rest would miss every crossing but leaving straight
/// after the stop makes one, the rest row is dropped with a `slow_pace` trade-off. No
/// crossing left → [`DEPARTURE_BUFFER_MISSED`] with ref IDs `[return route, access leg,
/// stop]`. `Err` is the encoded schedule failure.
#[allow(clippy::too_many_arguments)]
pub fn append_return(
    cat: &Catalog,
    trip: &NormalizedTrip,
    c: &Crossing<'_>,
    stop: &Place,
    date: NaiveDate,
    cursor: DateTime<Utc>,
    rows: &mut Vec<DayRow>,
    tradeoffs: &mut Vec<Tradeoff>,
    tz: Tz,
) -> Result<(), String> {
    let Some(ret) = c.ret else {
        return Ok(());
    };
    let terminal = c.far_terminal();
    let Some(access) = access_route(cat, trip, &stop.id, terminal) else {
        return Err(format!(
            "No route from {} back to {}",
            stop.name,
            place_name(cat, terminal)
        ));
    };
    let stop_end = rows
        .iter()
        .filter(|r| r.ref_id.as_deref() == Some(stop.id.as_str()))
        .map(|r| r.end_utc)
        .max()
        .unwrap_or(cursor);
    let walk = Duration::minutes(access.minutes);
    let Some(early_dep) = next_departure(ret, date, stop_end + walk, tz) else {
        let arrive = stop_end + walk;
        let buffer = ret.boarding_buffer_min.unwrap_or(0);
        let detail = match departures_on(ret, date, tz).last().copied() {
            Some(l) => {
                let by = l - Duration::minutes(buffer);
                format!(
                    "the last return crossing departs {} and needs a {buffer}-min boarding buffer (by {}). Missed by {} minutes; no later crossing.",
                    hm(l, tz),
                    hm(by, tz),
                    (arrive - by).num_minutes()
                )
            }
            None => "there is no return crossing that day.".to_string(),
        };
        let b = Blocking {
            reason_code: DEPARTURE_BUFFER_MISSED.into(),
            ref_ids: vec![ret.id.clone(), access.id.clone(), stop.id.clone()],
            message: format!(
                "{} ends {}; {} to {} takes {} min ({}); {detail}",
                stop.name,
                hm(stop_end, tz),
                mode_name(&access.mode),
                place_name(cat, terminal),
                access.minutes,
                hm(arrive, tz)
            ),
        };
        return Err(b.encode());
    };
    let (leave, dep) = match next_departure(ret, date, cursor.max(stop_end) + walk, tz) {
        Some(d) => (cursor.max(stop_end), d),
        None => {
            rows.retain(|r| {
                !(r.kind == RowKind::Rest && r.ref_id.is_none() && r.start_utc >= stop_end)
            });
            tradeoffs.push(Tradeoff {
                key: "slow_pace".into(),
                text: format!(
                    "Rest break dropped to make the {} return crossing.",
                    hm(early_dep, tz)
                ),
            });
            (stop_end, early_dep)
        }
    };
    if access.minutes > 0 {
        rows.push(travel_row(cat, access, leave, terminal, tz));
    }
    rows.extend(boarding_row(cat, ret, dep, tz));
    rows.push(travel_row(cat, ret, dep, &ret.to_place, tz));
    Ok(())
}
