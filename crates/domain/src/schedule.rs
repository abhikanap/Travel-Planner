//! Day schedule builder (TP-04): visits, meals, travel legs, buffers and rest with local and
//! UTC instants. All arithmetic is done on UTC instants, so durations are correct across DST.

use std::collections::BTreeSet;

use chrono::{DateTime, Duration, NaiveDate, NaiveTime, Utc};
use chrono_tz::Tz;

use crate::access;
use crate::brief::NormalizedTrip;
use crate::catalog::{Catalog, Offer, Place, Route};
use crate::paths;
use crate::sessions;
use crate::time::{parse_local, parse_time_on, to_local, to_utc, zone};
use crate::transit;
use crate::wire::{DayPlan, DayRow, RowKind, Tradeoff, maps_url};

/// Evening timed entries past the default day end (W04e1).
pub mod evening;

/// Buffer between consecutive stops ("walk to station and allow for delay").
pub const STOP_BUFFER_MIN: i64 = 15;
/// Airport buffer before a departing flight.
pub const AIRPORT_BUFFER_MIN: i64 = 120;
/// Unscheduled rest row.
pub const REST_MIN: i64 = 30;
pub const DEFAULT_MEAL_MIN: i64 = 45;
pub const DEFAULT_VISIT_MIN: i64 = 60;
/// Most optional (free, no-reservation) stops added per day.
pub const MAX_EXTRA_STOPS_PER_DAY: usize = 1;

fn hm(h: u32, m: u32) -> NaiveTime {
    NaiveTime::from_hms_opt(h, m, 0).expect("valid time")
}
const DAY_START: (u32, u32) = (9, 0);
const DAY_END: (u32, u32) = (20, 0);
const LOCAL_LAST_DAY_END: (u32, u32) = (18, 0);
/// Earliest local start for a dinner row.
const DINNER_EARLIEST: (u32, u32) = (17, 30);

/// What the schedule builder needs from one offer combination.
#[derive(Debug, Clone, Copy, Default)]
pub struct ScheduleInput<'a> {
    pub start: Option<NaiveDate>,
    pub transport: Option<&'a Offer>,
    pub transfer: Option<&'a Offer>,
    pub admission: Option<&'a Offer>,
    /// The combination's lodging; its place is where an evening timed stop returns (W04e1).
    pub lodging: Option<&'a Offer>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScheduledPlan {
    pub days: Vec<DayPlan>,
    /// Visit and meal place IDs in schedule order.
    pub stop_ids: Vec<String>,
    pub tradeoffs: Vec<Tradeoff>,
}

struct Ctx<'a> {
    cat: &'a Catalog,
    trip: &'a NormalizedTrip,
    tz: Tz,
    excluded: &'a BTreeSet<String>,
    /// Lodging place for the return after an evening timed stop (W04e1, `evening`).
    lodging: Option<&'a Place>,
    /// The trip's last day: no evening extension there.
    last_date: NaiveDate,
}

fn place_maps(p: &Place) -> Option<String> {
    Some(maps_url(p.maps_query.as_deref().unwrap_or(&p.name)))
}

/// Opening hours check: no opening data → no constraint.
fn fits_opening(
    p: &Place,
    date: NaiveDate,
    start: DateTime<Utc>,
    end: DateTime<Utc>,
    tz: Tz,
) -> bool {
    if p.opening.is_empty() {
        return true;
    }
    let (ls, le) = (to_local(start, tz), to_local(end, tz));
    p.opening.iter().filter(|w| w.date == date).any(|w| {
        match (parse_time_on(&w.open, date), parse_time_on(&w.close, date)) {
            (Some(o), Some(c)) => o <= ls && le <= c,
            _ => false,
        }
    })
}

/// Earliest allowed start for a place on `date`: its timed entry, else the opening time.
fn earliest_start(p: &Place, date: NaiveDate, tz: Tz) -> Option<(DateTime<Utc>, bool)> {
    if let Some(te) = &p.timed_entry {
        if let Some(lt) = parse_local(te) {
            return (lt.date() == date).then(|| (to_utc(lt, tz), true));
        }
        if let Some(t) = crate::time::parse_hm(te) {
            return Some((to_utc(date.and_time(t), tz), true));
        }
    }
    let open = p
        .opening
        .iter()
        .filter(|w| w.date == date)
        .filter_map(|w| parse_time_on(&w.open, date))
        .min();
    match open {
        Some(o) => Some((to_utc(o, tz), false)),
        None if p.opening.is_empty() => Some((
            to_utc(date.and_time(hm(DAY_START.0, DAY_START.1)), tz),
            false,
        )),
        None => None, // closed that date
    }
}

impl<'a> Ctx<'a> {
    fn route(&self, from: &str, to: &str) -> Option<&'a Route> {
        let mut rs: Vec<&Route> = self
            .cat
            .routes
            .iter()
            .filter(|r| access::leg_qualifies(r, self.trip))
            .filter(|r| {
                (r.from_place == from && r.to_place == to)
                    || (r.from_place == to && r.to_place == from)
            })
            .collect();
        rs.sort_by(|a, b| a.minutes.cmp(&b.minutes).then(a.id.cmp(&b.id)));
        rs.first().copied()
    }

    /// Legs from `from` to `to`: the direct route if there is one, else the shortest chain of
    /// at most [`paths::MAX_LEGS`] legs through non-excluded places (W04c; see `paths`).
    /// Each leg uses [`Ctx::route`], so leg eligibility rules apply to every leg.
    fn path(&self, from: &str, to: &str) -> Option<Vec<(&'a Route, &'a Place)>> {
        if let Some(r) = self.route(from, to) {
            return self.cat.place(to).map(|p| vec![(r, p)]);
        }
        let mut nodes: Vec<&str> = self
            .cat
            .routes
            .iter()
            .flat_map(|r| [r.from_place.as_str(), r.to_place.as_str()])
            .filter(|id| !self.excluded.contains(*id) && self.cat.place(id).is_some())
            .collect();
        nodes.sort_unstable();
        nodes.dedup();
        let found = paths::shortest_path(
            from,
            to,
            &nodes,
            paths::MAX_LEGS,
            |a, b| self.route(a, b),
            |r| r.buffer_min.unwrap_or(STOP_BUFFER_MIN) + r.minutes,
        )?;
        found
            .legs
            .into_iter()
            .map(|(r, pid)| self.cat.place(&pid).map(|p| (r, p)))
            .collect()
    }

    fn is_veg(p: &Place) -> bool {
        p.dietary
            .iter()
            .any(|d| d.eq_ignore_ascii_case("vegetarian") || d.eq_ignore_ascii_case("vegan"))
    }

    /// Buffer row (route `buffer_min`, default 15) and travel row for one leg; zero-minute
    /// rows are omitted.
    fn leg_rows(
        &self,
        r: &Route,
        to: &Place,
        start: DateTime<Utc>,
    ) -> (Vec<DayRow>, DateTime<Utc>) {
        let mut rows = Vec::new();
        let mut t = start;
        let buffer = r.buffer_min.unwrap_or(STOP_BUFFER_MIN);
        if buffer > 0 {
            let note = r
                .buffer_note
                .clone()
                .unwrap_or_else(|| format!("walk to {} and allow for delay", mode_stop(&r.mode)));
            rows.push(DayRow::from_start(
                t,
                buffer,
                self.tz,
                RowKind::Buffer,
                format!("Buffer · {note}"),
            ));
            t += Duration::minutes(buffer);
        }
        if r.minutes > 0 {
            rows.push(
                DayRow::from_start(
                    t,
                    r.minutes,
                    self.tz,
                    RowKind::Travel,
                    format!("Travel leg · {} to {}", mode_name(&r.mode), to.name),
                )
                .with_refs(Some(r.id.clone()), r.source_id.clone(), place_maps(to)),
            );
            t += Duration::minutes(r.minutes);
        }
        (rows, t)
    }

    fn visit_row(
        &self,
        p: &Place,
        start: DateTime<Utc>,
        minutes: i64,
        kind: RowKind,
        title: String,
    ) -> DayRow {
        DayRow::from_start(start, minutes, self.tz, kind, title).with_refs(
            Some(p.id.clone()),
            p.source_id.clone(),
            place_maps(p),
        )
    }

    /// Try buffer + travel + stop after `prev` at `cursor`; returns rows and new cursor.
    #[allow(clippy::too_many_arguments)]
    fn try_hop(
        &self,
        prev: Option<&Place>,
        p: &Place,
        date: NaiveDate,
        cursor: DateTime<Utc>,
        day_end: DateTime<Utc>,
        kind: RowKind,
        title: String,
    ) -> Option<(Vec<DayRow>, DateTime<Utc>)> {
        let mut rows = Vec::new();
        let mut t = cursor;
        if let Some(prev) = prev {
            // Direct route, or pass-through legs when there is none (W04c).
            for (r, to) in self.path(&prev.id, &p.id)? {
                let (rows_leg, t2) = self.leg_rows(r, to, t);
                rows.extend(rows_leg);
                t = t2;
            }
        } else if access::approach(self.cat, self.trip, p).is_err() {
            return None; // W04b: first stop of the day has no qualifying approach leg
        }
        let dur = p.duration_min.unwrap_or(if kind == RowKind::Meal {
            DEFAULT_MEAL_MIN
        } else {
            DEFAULT_VISIT_MIN
        });
        let (earliest, timed) = earliest_start(p, date, self.tz)?;
        let start = if timed {
            if t > earliest {
                return None; // missed the timed entry
            }
            earliest
        } else {
            t.max(earliest)
        };
        let end = start + Duration::minutes(dur);
        // W04e1: a timed entry may run past the default day end, up to the evening limit
        // minus the return to lodging (see `evening`); untimed stops keep `day_end`.
        let limit = if timed {
            self.timed_end_limit(p, date, day_end)
        } else {
            day_end
        };
        if end > limit || !fits_opening(p, date, start, end, self.tz) {
            return None;
        }
        if let Some(le) = p.last_entry.as_deref().and_then(|x| parse_time_on(x, date))
            && start > to_utc(le, self.tz)
        {
            return None;
        }
        // If we waited for the slot, travel rows still end before the stop starts.
        rows.push(self.visit_row(p, start, dur, kind, title));
        Some((rows, end))
    }
}

impl<'a> Ctx<'a> {
    /// Travel from `prev` (which ends at `prev_end`) into `p`, leaving as late as possible so
    /// that any wait for `p`'s slot happens at `prev`; a wait of at least [`REST_MIN`] becomes
    /// an unscheduled rest row at `prev` (W04c). Returns rows and the new cursor.
    #[allow(clippy::too_many_arguments)]
    fn hop_late(
        &self,
        prev: &'a Place,
        prev_end: DateTime<Utc>,
        p: &'a Place,
        date: NaiveDate,
        day_end: DateTime<Utc>,
        title: String,
    ) -> Option<(Vec<DayRow>, DateTime<Utc>)> {
        let (rows, end) = self.try_hop(
            Some(prev),
            p,
            date,
            prev_end,
            day_end,
            RowKind::Visit,
            title,
        )?;
        let visit = rows.last()?.clone();
        let legs = self.path(&prev.id, &p.id)?;
        let travel: i64 = legs
            .iter()
            .map(|(r, _)| r.buffer_min.unwrap_or(STOP_BUFFER_MIN) + r.minutes)
            .sum();
        let depart = visit.start_utc - Duration::minutes(travel);
        if depart <= prev_end {
            return Some((rows, end));
        }
        let mut out = Vec::new();
        if depart - prev_end >= Duration::minutes(REST_MIN) {
            let rest_end = prev_end + Duration::minutes(REST_MIN);
            let row = if fits_opening(prev, date, prev_end, rest_end, self.tz) {
                DayRow::from_start(
                    prev_end,
                    REST_MIN,
                    self.tz,
                    RowKind::Rest,
                    format!("Unscheduled rest · {}", prev.name),
                )
                .with_refs(
                    Some(prev.id.clone()),
                    prev.source_id.clone(),
                    place_maps(prev),
                )
            } else {
                DayRow::from_start(
                    prev_end,
                    REST_MIN,
                    self.tz,
                    RowKind::Rest,
                    "Unscheduled rest",
                )
            };
            out.push(row);
        }
        let mut t = depart;
        for (r, to) in legs {
            let (leg, t2) = self.leg_rows(r, to, t);
            out.extend(leg);
            t = t2;
        }
        out.push(visit);
        Some((out, end))
    }

    /// Lunch before the anchor's fixed slot on the same day (W04c): lunch from the day's
    /// pre-anchor cursor, then the chain to the anchor. An intermediate point of interest on
    /// that chain becomes a visit only when the trip asks for its category (interest or
    /// preference) and it is a free, no-reservation stop that keeps the anchor reachable;
    /// otherwise it is a pass-through leg.
    #[allow(clippy::too_many_arguments)]
    fn lunch_before_anchor(
        &self,
        restaurants: &[&'a Place],
        anchor: &'a Place,
        anchor_title: &str,
        date: NaiveDate,
        start: (DateTime<Utc>, Option<&'a Place>),
        day_end: DateTime<Utc>,
        used: &BTreeSet<String>,
    ) -> Option<LunchChain<'a>> {
        let asked: Vec<&str> = self
            .trip
            .interests
            .iter()
            .chain(self.trip.preferred.iter())
            .map(String::as_str)
            .collect();
        for &r in restaurants {
            let title = if Ctx::is_veg(r) {
                format!("Vegetarian lunch · {}", r.name)
            } else {
                format!("Lunch · {}", r.name)
            };
            let Some((mut rows, lunch_end)) =
                self.try_hop(start.1, r, date, start.0, day_end, RowKind::Meal, title)
            else {
                continue;
            };
            let Some(path) = self.path(&r.id, &anchor.id) else {
                continue;
            };
            let mids = path[..path.len() - 1].iter().map(|(_, p)| *p).filter(|m| {
                m.is_poi()
                    && m.category != "restaurant"
                    && m.rest_spot != Some(true)
                    && asked.contains(&m.category.as_str())
                    && m.cost_minor.unwrap_or(0) == 0
                    && m.reservation.as_deref() != Some("required")
                    && !used.contains(&m.id)
            });
            let mut chain: Option<(Vec<DayRow>, DateTime<Utc>, Option<&'a Place>)> = None;
            for m in mids {
                let visit = self.try_hop(
                    Some(r),
                    m,
                    date,
                    lunch_end,
                    day_end,
                    RowKind::Visit,
                    format!("{} visit", m.name),
                );
                if let Some((mrows, mend)) = visit
                    && let Some((arows, aend)) =
                        self.hop_late(m, mend, anchor, date, day_end, anchor_title.into())
                {
                    let mut all = mrows;
                    all.extend(arows);
                    chain = Some((all, aend, Some(m)));
                    break;
                }
            }
            let chain = chain.or_else(|| {
                self.hop_late(r, lunch_end, anchor, date, day_end, anchor_title.into())
                    .map(|(a, e)| (a, e, None))
            });
            if let Some((more, end, mid)) = chain {
                rows.extend(more);
                return Some(LunchChain {
                    rows,
                    end,
                    lunch: r,
                    mid,
                });
            }
        }
        None
    }
}

/// A lunch scheduled before the anchor, with the chain into the anchor's slot.
struct LunchChain<'a> {
    rows: Vec<DayRow>,
    end: DateTime<Utc>,
    lunch: &'a Place,
    mid: Option<&'a Place>,
}

fn mode_name(mode: &str) -> &str {
    match mode {
        "subway" => "train",
        "walk" => "walk",
        "car" => "car",
        "ferry" => "ferry",
        "bus" => "bus",
        "air" => "flight",
        other => other,
    }
}
fn mode_stop(mode: &str) -> &str {
    match mode {
        "subway" => "station",
        "ferry" => "terminal",
        "bus" => "stop",
        "car" => "pickup point",
        _ => "next stop",
    }
}

/// Build the daily schedule for one combination. `Err(reason)` means the combination is
/// infeasible (e.g. a timed entry cannot be met or a required lunch cannot be placed).
pub fn build_schedule(
    cat: &Catalog,
    trip: &NormalizedTrip,
    input: &ScheduleInput<'_>,
    excluded_places: &BTreeSet<String>,
) -> Result<ScheduledPlan, String> {
    let tz = zone(&trip.timezone);
    let start_date = input.start.unwrap_or(trip.start);
    let end_date = trip.end_for(start_date);
    let ctx = Ctx {
        cat,
        trip,
        tz,
        excluded: excluded_places,
        lodging: input
            .lodging
            .and_then(|l| l.attributes.place_id.as_deref())
            .and_then(|pid| cat.place(pid)),
        last_date: end_date,
    };
    let mut tradeoffs = Vec::new();

    let one_way = input
        .transfer
        .and_then(|t| t.attributes.transfer_minutes)
        .map(|m| (m + 1) / 2)
        .unwrap_or(0);
    let transfer_title = input
        .transfer
        .map(|t| t.title.clone())
        .unwrap_or_else(|| "Airport transfer".into());

    // (date, rows, earliest start, latest end)
    #[allow(clippy::type_complexity)]
    let mut days: Vec<(NaiveDate, Vec<DayRow>, DateTime<Utc>, DateTime<Utc>)> = Vec::new();
    let mut d = start_date;
    while d <= end_date {
        let ds = to_utc(d.and_time(hm(DAY_START.0, DAY_START.1)), tz);
        let de_hm = if d == end_date && trip.local_only {
            LOCAL_LAST_DAY_END
        } else {
            DAY_END
        };
        let de = to_utc(d.and_time(hm(de_hm.0, de_hm.1)), tz);
        days.push((d, Vec::new(), ds, de));
        d = d.succ_opt().expect("date");
    }

    // Arrival: flight row, transfer row; day one starts after arrival + transfer.
    if let Some(tr) = input.transport {
        let otz = zone(&tr.local_zone);
        let arrive = tr.attributes.arrive_local.as_deref().and_then(parse_local);
        let depart = tr.attributes.depart_local.as_deref().and_then(parse_local);
        if let Some(arr) = arrive {
            let arr_utc = to_utc(arr, otz);
            let day = &mut days[0];
            if let Some(dep) = depart {
                day.1.push(
                    DayRow::from_instants(
                        to_utc(dep, otz),
                        arr_utc,
                        tz,
                        RowKind::Travel,
                        format!("Travel leg · {}", tr.title),
                    )
                    .with_refs(Some(tr.id.clone()), tr.source_id.clone(), None),
                );
            }
            if one_way > 0 {
                day.1.push(
                    DayRow::from_start(
                        arr_utc,
                        one_way,
                        tz,
                        RowKind::Travel,
                        format!(
                            "Travel leg · {transfer_title} from {}",
                            tr.attributes
                                .airport
                                .clone()
                                .unwrap_or_else(|| "airport".into())
                        ),
                    )
                    .with_refs(
                        input.transfer.map(|t| t.id.clone()),
                        input.transfer.and_then(|t| t.source_id.clone()),
                        None,
                    ),
                );
            }
            day.2 = day.2.max(arr_utc + Duration::minutes(one_way));
        }
        // Departure: last activity ends before departure − transfer − airport buffer.
        let ret = tr
            .attributes
            .return_departure()
            .as_deref()
            .and_then(parse_local);
        let ret = match ret {
            Some(r) => r,
            None => {
                tradeoffs.push(Tradeoff {
                    key: "departure_time".into(),
                    text: "Return departure time not in the quote; assumed 18:00 on the last day."
                        .into(),
                });
                end_date.and_time(hm(18, 0))
            }
        };
        let ret_utc = to_utc(ret, otz);
        let buffer_start = ret_utc - Duration::minutes(AIRPORT_BUFFER_MIN);
        let transfer_start = buffer_start - Duration::minutes(one_way);
        let last = days.last_mut().expect("at least one day");
        if one_way > 0 {
            last.1.push(
                DayRow::from_start(
                    transfer_start,
                    one_way,
                    tz,
                    RowKind::Travel,
                    format!(
                        "Travel leg · {transfer_title} to {}",
                        tr.attributes
                            .airport
                            .clone()
                            .unwrap_or_else(|| "airport".into())
                    ),
                )
                .with_refs(
                    input.transfer.map(|t| t.id.clone()),
                    input.transfer.and_then(|t| t.source_id.clone()),
                    None,
                ),
            );
        }
        last.1.push(DayRow::from_start(
            buffer_start,
            AIRPORT_BUFFER_MIN,
            tz,
            RowKind::Buffer,
            "Buffer · airport check-in and security",
        ));
        last.3 = last.3.min(transfer_start);
    }

    let mut stop_ids: Vec<String> = Vec::new();
    let mut used: BTreeSet<String> = BTreeSet::new();
    let veg_required = trip.requires("vegetarian_lunch");
    let veg_preferred = trip.prefers("vegetarian_lunch");

    // Anchor: the admission's place, on the first day it fits. A dated ticket session pins it
    // to that date and entry time (W04e2, `sessions`).
    let base_anchor = input
        .admission
        .and_then(|a| a.attributes.place_id.as_deref())
        .and_then(|pid| cat.place(pid));
    let session_anchor = input
        .admission
        .zip(base_anchor)
        .and_then(|(a, p)| sessions::session_place(p, a));
    let anchor = session_anchor.as_ref().or(base_anchor);
    let mut anchor_day: Option<usize> = None;
    let mut crossing_day: Option<(usize, transit::Crossing)> = None;
    // (row index where the anchor's rows start, cursor before the anchor, anchor title)
    #[allow(clippy::type_complexity)]
    let mut anchor_pre: Option<(usize, (DateTime<Utc>, Option<&Place>), String)> = None;
    let mut cursors: Vec<(DateTime<Utc>, Option<&Place>)> =
        days.iter().map(|d| (d.2, None)).collect();
    if let Some(p) = anchor {
        if excluded_places.contains(&p.id) {
            return Err(format!("{} is excluded", p.name));
        }
        access::approach(cat, trip, p).map_err(|e| e.to_string())?;
        if let Some(a) = input.admission {
            sessions::check_in_trip(p, a, start_date, end_date)?;
        }
        for (i, day) in days.iter_mut().enumerate() {
            let title = format!(
                "{} visit{}",
                p.name,
                if p.timed_entry.is_some() {
                    " within its reserved window"
                } else {
                    ""
                }
            );
            // W04a: a stop behind a scheduled crossing waits for its departure (transit.rs).
            let crossing = transit::crossing_into(cat, trip, p);
            let (pre, ready) = match &crossing {
                Some(c) => {
                    let target = earliest_start(p, day.0, tz).map(|e| e.0);
                    match transit::outbound_rows(cat, c, day.0, cursors[i].0, target, tz) {
                        Some(x) => x,
                        None => continue,
                    }
                }
                None => (Vec::new(), cursors[i].0),
            };
            if let Some((rows, end)) =
                ctx.try_hop(None, p, day.0, ready, day.3, RowKind::Visit, title.clone())
            {
                // W04c lunch-first rebuilds from here; it does not model crossings, so it
                // is offered only when the anchor is not behind a scheduled crossing.
                if crossing.is_none() {
                    anchor_pre = Some((day.1.len(), cursors[i], title));
                }
                day.1.extend(pre);
                crossing_day = crossing.map(|c| (i, c));
                day.1.extend(rows);
                cursors[i] = (end, Some(p));
                anchor_day = Some(i);
                stop_ids.push(p.id.clone());
                used.insert(p.id.clone());
                break;
            }
        }
        if anchor_day.is_none() {
            // W04e2: a dated session outside the trip or out of reach.
            if let Some(reason) = input
                .admission
                .zip(base_anchor)
                .and_then(|(a, b)| sessions::unreachable_reason(b, a))
            {
                return Err(reason);
            }
            // W04e1: say so when the evening limit is what blocks a timed stop.
            if let Some(reason) = ctx.evening_reason(p, days.iter().map(|d| (d.0, d.3))) {
                return Err(reason);
            }
            return Err(format!(
                "{} cannot be visited within its opening or timed-entry window",
                p.name
            ));
        }
    }

    // Lunch after the anchor (or on day one).
    let lunch_day = anchor_day.unwrap_or(0);
    let mut restaurants: Vec<&Place> = cat
        .places
        .iter()
        .filter(|p| p.is_poi() && p.category == "restaurant" && !excluded_places.contains(&p.id))
        .filter(|p| p.meal_slots.is_empty() || p.meal_slots.iter().any(|m| m == "lunch"))
        .filter(|p| !veg_required || Ctx::is_veg(p))
        .collect();
    restaurants.sort_by(|a, b| {
        let va = (veg_preferred || veg_required) && Ctx::is_veg(a);
        let vb = (veg_preferred || veg_required) && Ctx::is_veg(b);
        vb.cmp(&va).then(a.id.cmp(&b.id))
    });
    if let Some(prev) = cursors[lunch_day].1 {
        restaurants.sort_by_key(|r| {
            ctx.route(&prev.id, &r.id)
                .map(|x| x.minutes)
                .unwrap_or(i64::MAX)
        });
        if veg_preferred && !veg_required {
            restaurants.sort_by_key(|r| !Ctx::is_veg(r));
        }
    }
    let mut lunch: Option<&Place> = None;
    {
        let day = &mut days[lunch_day];
        let (cur, prev) = cursors[lunch_day];
        for r in &restaurants {
            let title = if Ctx::is_veg(r) {
                format!("Vegetarian lunch · {}", r.name)
            } else {
                format!("Lunch · {}", r.name)
            };
            if let Some((rows, end)) = ctx.try_hop(prev, r, day.0, cur, day.3, RowKind::Meal, title)
            {
                day.1.extend(rows);
                cursors[lunch_day] = (end, Some(r));
                stop_ids.push(r.id.clone());
                used.insert(r.id.clone());
                lunch = Some(r);
                break;
            }
        }
    }
    // No lunch after the anchor: try lunch first, then the (multi-leg) chain into the anchor's
    // slot on the same day (W04c, gold-bk-veg-lunch).
    if lunch.is_none()
        && let (Some(a), Some((idx, pre, title))) = (anchor, anchor_pre.as_ref())
        && anchor_day == Some(lunch_day)
    {
        let day = &mut days[lunch_day];
        if let Some(c) = ctx.lunch_before_anchor(&restaurants, a, title, day.0, *pre, day.3, &used)
        {
            day.1.truncate(*idx);
            day.1.extend(c.rows);
            cursors[lunch_day] = (c.end, Some(a));
            stop_ids.retain(|id| id != &a.id);
            stop_ids.push(c.lunch.id.clone());
            used.insert(c.lunch.id.clone());
            if let Some(m) = c.mid {
                stop_ids.push(m.id.clone());
                used.insert(m.id.clone());
            }
            stop_ids.push(a.id.clone());
            lunch = Some(c.lunch);
        }
    }
    match lunch {
        None if veg_required => {
            if let Some(a) = anchor
                && !restaurants.is_empty()
                && restaurants.iter().all(|r| ctx.path(&r.id, &a.id).is_none())
            {
                return Err(format!(
                    "No vegetarian lunch can be reached: no route of at most {} legs links a \
                     vegetarian lunch place with {}",
                    paths::MAX_LEGS,
                    a.name
                ));
            }
            return Err("No vegetarian lunch can be reached within opening hours".into());
        }
        None if veg_preferred => tradeoffs.push(Tradeoff {
            key: "vegetarian_lunch".into(),
            text: "No vegetarian lunch fits this plan.".into(),
        }),
        Some(l) if veg_preferred && !Ctx::is_veg(l) => tradeoffs.push(Tradeoff {
            key: "vegetarian_lunch".into(),
            text: format!("{} has no verified vegetarian option.", l.name),
        }),
        _ => {}
    }

    // Unscheduled rest on the lunch day, at a rest spot reachable from the last stop if any.
    {
        let day = &mut days[lunch_day];
        let (cur, prev) = cursors[lunch_day];
        // A rest placed while waiting for a fixed slot (W04c) already covers this day.
        let mut placed = day.1.iter().any(|r| r.kind == RowKind::Rest);
        if !placed && let Some(prev) = prev {
            let mut spots: Vec<(&Route, &Place)> = cat
                .places
                .iter()
                .filter(|p| p.rest_spot == Some(true) && !excluded_places.contains(&p.id))
                .filter_map(|p| ctx.route(&prev.id, &p.id).map(|r| (r, p)))
                .collect();
            spots.sort_by(|a, b| {
                (a.0.minutes + a.0.buffer_min.unwrap_or(STOP_BUFFER_MIN))
                    .cmp(&(b.0.minutes + b.0.buffer_min.unwrap_or(STOP_BUFFER_MIN)))
                    .then(a.1.id.cmp(&b.1.id))
            });
            for (r, spot) in spots {
                let (mut rows, t) = ctx.leg_rows(r, spot, cur);
                let end = t + Duration::minutes(REST_MIN);
                if end <= day.3 && fits_opening(spot, day.0, t, end, tz) {
                    rows.push(
                        DayRow::from_start(
                            t,
                            REST_MIN,
                            tz,
                            RowKind::Rest,
                            format!("Unscheduled rest · {}", spot.name),
                        )
                        .with_refs(
                            Some(spot.id.clone()),
                            spot.source_id.clone(),
                            place_maps(spot),
                        ),
                    );
                    day.1.extend(rows);
                    cursors[lunch_day] = (end, Some(spot));
                    used.insert(spot.id.clone());
                    placed = true;
                    break;
                }
            }
        }
        if !placed {
            if cur + Duration::minutes(REST_MIN) <= day.3 {
                day.1.push(DayRow::from_start(
                    cur,
                    REST_MIN,
                    tz,
                    RowKind::Rest,
                    "Unscheduled rest",
                ));
                cursors[lunch_day].0 = cur + Duration::minutes(REST_MIN);
            } else {
                tradeoffs.push(Tradeoff {
                    key: "slow_pace".into(),
                    text: "No room for an unscheduled rest break.".into(),
                });
            }
        }
    }

    // Optional free stops (no ticket, no reservation), interest-matched first.
    let interests: Vec<&str> = trip
        .interests
        .iter()
        .chain(trip.preferred.iter())
        .map(String::as_str)
        .collect();
    let mut extras: Vec<&Place> = cat
        .places
        .iter()
        .filter(|p| {
            p.is_poi()
                && p.category != "restaurant"
                && p.rest_spot != Some(true)
                && !excluded_places.contains(&p.id)
        })
        .filter(|p| p.cost_minor.unwrap_or(0) == 0 && p.reservation.as_deref() != Some("required"))
        .collect();
    extras.sort_by(|a, b| {
        let ia = interests.contains(&a.category.as_str());
        let ib = interests.contains(&b.category.as_str());
        ib.cmp(&ia).then(a.id.cmp(&b.id))
    });
    for (i, day) in days.iter_mut().enumerate() {
        let mut added = 0;
        for p in &extras {
            if added >= MAX_EXTRA_STOPS_PER_DAY {
                break;
            }
            if used.contains(&p.id) {
                continue;
            }
            let (cur, prev) = cursors[i];
            if let Some((rows, end)) = ctx.try_hop(
                prev,
                p,
                day.0,
                cur,
                day.3,
                RowKind::Visit,
                format!("{} visit", p.name),
            ) {
                day.1.extend(rows);
                cursors[i] = (end, Some(p));
                stop_ids.push(p.id.clone());
                used.insert(p.id.clone());
                added += 1;
            }
        }
    }

    // Dinner, only when the traveler asked for one (vegetarian_dinner required or preferred).
    // A required dinner that cannot be placed at a place with vegetarian evidence makes the
    // combination infeasible; it must never be dropped silently (found by eval case
    // gold-bk-veg-dinner, 2026-12-13).
    let dinner_required = trip.requires("vegetarian_dinner");
    let dinner_preferred = trip.prefers("vegetarian_dinner");
    if dinner_required || dinner_preferred {
        let mut diners: Vec<&Place> = cat
            .places
            .iter()
            .filter(|p| {
                p.is_poi() && p.category == "restaurant" && !excluded_places.contains(&p.id)
            })
            .filter(|p| p.meal_slots.is_empty() || p.meal_slots.iter().any(|m| m == "dinner"))
            .filter(|p| !dinner_required || Ctx::is_veg(p))
            .filter(|p| !used.contains(&p.id))
            .collect();
        diners.sort_by(|a, b| Ctx::is_veg(b).cmp(&Ctx::is_veg(a)).then(a.id.cmp(&b.id)));
        let mut dinner: Option<&Place> = None;
        'days: for (i, day) in days.iter_mut().enumerate() {
            let (cur, prev) = cursors[i];
            let evening = to_utc(day.0.and_time(hm(DINNER_EARLIEST.0, DINNER_EARLIEST.1)), tz);
            for r in &diners {
                let title = if Ctx::is_veg(r) {
                    format!("Vegetarian dinner · {}", r.name)
                } else {
                    format!("Dinner · {}", r.name)
                };
                if let Some((rows, end)) = ctx.try_hop(
                    prev,
                    r,
                    day.0,
                    cur.max(evening),
                    day.3,
                    RowKind::Meal,
                    title,
                ) {
                    day.1.extend(rows);
                    cursors[i] = (end, Some(r));
                    stop_ids.push(r.id.clone());
                    used.insert(r.id.clone());
                    dinner = Some(r);
                    break 'days;
                }
            }
        }
        match dinner {
            None if dinner_required => {
                return Err(
                    "No dinner place with vegetarian evidence can be reached in the evening".into(),
                );
            }
            None => tradeoffs.push(Tradeoff {
                key: "vegetarian_dinner".into(),
                text: "No vegetarian dinner fits this plan.".into(),
            }),
            Some(d) if !Ctx::is_veg(d) => tradeoffs.push(Tradeoff {
                key: "vegetarian_dinner".into(),
                text: format!("{} has no verified vegetarian option.", d.name),
            }),
            _ => {}
        }
    }

    if let Some((i, c)) = crossing_day
        && let (cursor, Some(last)) = cursors[i]
    {
        let day = &mut days[i];
        transit::append_return(
            cat,
            trip,
            &c,
            last,
            day.0,
            cursor,
            &mut day.1,
            &mut tradeoffs,
            tz,
        )?;
    }

    // W04e1: a day that runs past its default end (an evening timed stop) ends with the
    // return to lodging. Days behind a scheduled crossing already end with the crossing.
    for (i, day) in days.iter_mut().enumerate() {
        if let (cursor, Some(last)) = cursors[i]
            && cursor > day.3
            && crossing_day.as_ref().is_none_or(|c| c.0 != i)
        {
            day.1.extend(ctx.return_to_lodging(last, cursor));
        }
    }

    // Preference trade-offs from scheduled stops.
    if trip.prefers("step_free") {
        for id in &stop_ids {
            if let Some(p) = cat.place(id)
                && p.step_free != Some(true)
            {
                tradeoffs.push(Tradeoff {
                    key: "step_free".into(),
                    text: format!("Step-free entry unverified at {}.", p.name),
                });
            }
        }
    }
    tradeoffs.extend(access::approach_tradeoffs(
        cat,
        trip,
        days.iter().map(|d| &d.1[..]),
    ));
    for pref in &trip.preferred {
        let is_category = cat.places.iter().any(|p| &p.category == pref);
        if is_category
            && !stop_ids
                .iter()
                .any(|id| cat.place(id).is_some_and(|p| &p.category == pref))
        {
            tradeoffs.push(Tradeoff {
                key: pref.clone(),
                text: format!("No {pref} stop fits this plan."),
            });
        }
    }
    let _ = ctx.excluded;

    let fallback_borough = stop_ids
        .iter()
        .find_map(|id| cat.place(id).and_then(|p| p.borough.clone()))
        .unwrap_or_else(|| "Manhattan".to_string());
    let days = days
        .into_iter()
        .map(|(date, mut rows, _, _)| {
            rows.sort_by(|a, b| {
                a.start_utc
                    .cmp(&b.start_utc)
                    .then(a.end_utc.cmp(&b.end_utc))
            });
            let borough = rows
                .iter()
                .filter(|r| matches!(r.kind, RowKind::Visit | RowKind::Meal))
                .find_map(|r| {
                    r.ref_id
                        .as_deref()
                        .and_then(|id| cat.place(id))
                        .and_then(|p| p.borough.clone())
                })
                .unwrap_or_else(|| fallback_borough.clone());
            DayPlan {
                date,
                borough,
                rows,
            }
        })
        .collect();
    Ok(ScheduledPlan {
        days,
        stop_ids,
        tradeoffs,
    })
}
