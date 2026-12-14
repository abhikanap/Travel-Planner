//! W04a: scheduled ferry departures and boarding buffers (`transit.rs`), checked against the
//! Staten Island scenario cases in `fixtures/nyc/v1/scenarios/staten-island.json`.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use chrono::{NaiveDate, TimeZone, Utc};
use tp_domain::schedule::{ScheduleInput, build_schedule};
use tp_domain::testkit::{clock_utc, today};
use tp_domain::transit::{Blocking, DEPARTURE_BUFFER_MISSED, next_departure};
use tp_domain::{
    Catalog, Label, NormalizedTrip, PlanOptions, PlanOutcome, Route, RowKind, plan, validate_brief,
};

fn fixture_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/nyc/v1")
}

fn catalog() -> Catalog {
    Catalog::load(&fixture_dir()).expect("fixtures/nyc/v1 loads")
}

/// The brief of a case in the Staten Island scenario file.
fn scenario_trip(case_id: &str) -> NormalizedTrip {
    let raw = std::fs::read_to_string(fixture_dir().join("scenarios/staten-island.json")).unwrap();
    let v: serde_json::Value = serde_json::from_str(&raw).unwrap();
    let case = v["cases"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["case_id"] == case_id)
        .unwrap_or_else(|| panic!("case {case_id}"));
    let brief = serde_json::from_value(case["brief"].clone()).unwrap();
    validate_brief(&brief, today()).expect("valid brief")
}

fn run(cat: &Catalog, trip: &NormalizedTrip) -> PlanOutcome {
    plan(
        cat,
        trip,
        &PlanOptions {
            now: Some(clock_utc()),
            ..Default::default()
        },
    )
}

const GOLD_REFS: [&str; 3] = [
    "rt-si-ferry-return",
    "rt-si-greenbelt-terminal-bus",
    "pl-si-greenbelt",
];

#[test]
fn gold_si_ferry_buffer_is_infeasible_with_departure_buffer_missed() {
    let cat = catalog();
    let trip = scenario_trip("gold-si-ferry-buffer");
    let out = run(&cat, &trip);
    assert!(
        out.variants.is_empty(),
        "expected infeasible, got {:?}",
        out.variants.iter().map(|v| v.label).collect::<Vec<_>>()
    );
    assert_eq!(out.missing_labels.len(), 4);
    let w = out
        .warnings
        .iter()
        .find(|w| w.code == DEPARTURE_BUFFER_MISSED)
        .unwrap_or_else(|| panic!("no departure_buffer_missed warning in {:?}", out.warnings));
    assert_eq!(w.item_id.as_deref(), Some("rt-si-ferry-return"));
    assert!(
        w.message
            .ends_with(&format!("(refs: {})", GOLD_REFS.join(", "))),
        "{}",
        w.message
    );
}

#[test]
fn gold_si_ferry_buffer_schedule_reports_exact_refs_and_arithmetic() {
    let cat = catalog();
    let trip = scenario_trip("gold-si-ferry-buffer");
    let offer = |id: &str| cat.offers.iter().find(|o| o.id == id).unwrap();
    let input = ScheduleInput {
        start: Some(trip.start),
        transport: None,
        transfer: Some(offer("off-si-transfer-a")),
        admission: Some(offer("off-si-adm-greenbelt")),
        lodging: None,
    };
    let err = build_schedule(&cat, &trip, &input, &BTreeSet::new()).expect_err("infeasible");
    let b = Blocking::decode(&err).unwrap_or_else(|| panic!("not a structured block: {err}"));
    assert_eq!(b.reason_code, DEPARTURE_BUFFER_MISSED);
    assert_eq!(b.ref_ids, GOLD_REFS.map(String::from).to_vec());
    // Walk ends 16:20; bus 35 min → 16:55; last crossing 17:00 needs boarding by 16:50.
    for part in [
        "ends 16:20",
        "35 min (16:55)",
        "departs 17:00",
        "by 16:50",
        "Missed by 5 minutes",
    ] {
        assert!(
            b.message.contains(part),
            "missing {part:?} in {}",
            b.message
        );
    }
}

#[test]
fn gold_si_museum_stays_feasible_with_crossings_on_listed_departures() {
    let cat = catalog();
    let trip = scenario_trip("gold-si-museum");
    let out = run(&cat, &trip);
    let value = out
        .variants
        .iter()
        .find(|v| v.label == Label::Value)
        .expect("value variant");
    assert_eq!(value.cash_total_minor, 13_600);
    let mut ids = value.offer_ids.clone();
    ids.sort();
    assert_eq!(
        ids,
        vec!["off-si-adm-museum", "off-si-meals-b", "off-si-transfer-b"]
    );
    let rows: Vec<_> = value.days.iter().flat_map(|d| &d.rows).collect();
    for r in &rows {
        println!(
            "{}-{} {:?} {} {:?}",
            &r.start_local[11..],
            &r.end_local[11..],
            r.kind,
            r.title,
            r.ref_id
        );
    }
    for w in rows.windows(2) {
        assert!(
            w[0].end_utc <= w[1].start_utc,
            "overlap: {:?} / {:?}",
            w[0],
            w[1]
        );
    }
    let travel = |rid: &str| {
        rows.iter()
            .find(|r| r.kind == RowKind::Travel && r.ref_id.as_deref() == Some(rid))
            .unwrap_or_else(|| panic!("no travel row for {rid}"))
    };
    let route = |rid: &str| cat.routes.iter().find(|r| r.id == rid).unwrap();
    for rid in ["rt-si-ferry-out", "rt-si-ferry-return"] {
        let row = travel(rid);
        let hhmm = &row.start_local[11..16];
        assert!(
            route(rid).departures_local.iter().any(|d| d == hhmm),
            "{rid} starts {hhmm}, not a listed departure"
        );
        // A boarding-buffer row ends exactly at the departure.
        assert!(
            rows.iter().any(|r| r.kind == RowKind::Buffer
                && r.end_utc == row.start_utc
                && r.duration_min == 10),
            "no boarding buffer before {rid}"
        );
    }
    let museum = rows
        .iter()
        .find(|r| r.ref_id.as_deref() == Some("pl-si-museum"))
        .unwrap();
    assert!(travel("rt-si-ferry-out").end_utc <= museum.start_utc);
    assert!(museum.end_utc <= travel("rt-si-ferry-return").start_utc);
}

fn ferry(departures: &[&str], buffer: i64) -> Route {
    Route {
        id: "rt-test-ferry".into(),
        from_place: "a".into(),
        to_place: "b".into(),
        mode: "ferry".into(),
        minutes: 25,
        available: true,
        departures_local: departures.iter().map(|s| s.to_string()).collect(),
        boarding_buffer_min: Some(buffer),
        ..Default::default()
    }
}

#[test]
fn boundary_arrival_at_departure_minus_buffer_boards_one_minute_later_waits() {
    let tz = chrono_tz::America::New_York;
    let date = NaiveDate::from_ymd_opt(2027, 5, 15).unwrap();
    let r = ferry(&["16:00", "17:00"], 10);
    let at = |h: u32, m: u32| {
        tz.with_ymd_and_hms(2027, 5, 15, h, m, 0)
            .unwrap()
            .with_timezone(&Utc)
    };
    assert_eq!(next_departure(&r, date, at(15, 50), tz), Some(at(16, 0)));
    assert_eq!(next_departure(&r, date, at(15, 51), tz), Some(at(17, 0)));
    assert_eq!(next_departure(&r, date, at(16, 50), tz), Some(at(17, 0)));
    assert_eq!(next_departure(&r, date, at(16, 51), tz), None);
}

#[test]
fn blocking_round_trips_and_plain_reasons_do_not_decode() {
    let b = Blocking {
        reason_code: DEPARTURE_BUFFER_MISSED.into(),
        ref_ids: GOLD_REFS.map(String::from).to_vec(),
        message: "Walk ends 16:20; bus [35 min]".into(),
    };
    assert_eq!(Blocking::decode(&b.encode()), Some(b));
    assert_eq!(Blocking::decode("No vegetarian lunch can be reached"), None);
    assert_eq!(Blocking::decode("Gallery [closed]"), None);
}
