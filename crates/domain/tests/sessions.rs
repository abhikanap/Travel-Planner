//! Dated ticket sessions (W04e2): an admission with `attributes.session_local` is placed only
//! on that date, starting at the session time; outside the trip or unreachable → the
//! combination is unschedulable with a clear reason; undated admissions are unchanged.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use tp_domain::schedule::{ScheduleInput, build_schedule};
use tp_domain::sessions;
use tp_domain::testkit::{clock_utc, today, worked_brief, worked_catalog};
use tp_domain::{
    Catalog, Label, MissingReason, PlanOptions, PlanOutcome, RowKind, plan, validate_brief,
};

fn fixture_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/nyc/v1")
}

fn fixture_catalog() -> Option<Catalog> {
    let dir = fixture_dir();
    if !dir.join("offers.json").exists() {
        eprintln!("skipping: {} not present", dir.display());
        return None;
    }
    Some(Catalog::load(&dir).unwrap())
}

/// Brief of scenario bronx/gold-bx-weekend (fixtures/nyc/v1/scenarios/bronx.json).
fn bx_weekend_brief() -> tp_domain::TripBrief {
    serde_json::from_value(serde_json::json!({
        "destination": "nyc", "origin": "BOS", "local_only": false,
        "dates": {"start": "2027-04-24", "end": "2027-04-25"},
        "party": {"adults": 2, "child_age_bands": ["6-12"], "rooms": 1},
        "budget": {"currency": "USD", "minor": 120000},
        "required": [], "preferred": [], "interests": ["outdoor", "occasion"]
    }))
    .unwrap()
}

fn run(cat: &Catalog, brief: &tp_domain::TripBrief) -> PlanOutcome {
    let trip = validate_brief(brief, today()).unwrap();
    plan(
        cat,
        &trip,
        &PlanOptions {
            now: Some(clock_utc()),
            ..Default::default()
        },
    )
}

/// The single visit row of `place_id` in a variant: (date, start HH:MM, end HH:MM, minutes).
fn visit(v: &tp_domain::Variant, place_id: &str) -> (String, String, String, i64) {
    let hits: Vec<_> = v
        .days
        .iter()
        .flat_map(|d| d.rows.iter().map(move |r| (d, r)))
        .filter(|(_, r)| r.kind == RowKind::Visit && r.ref_id.as_deref() == Some(place_id))
        .collect();
    assert_eq!(hits.len(), 1, "{place_id} visited {} times", hits.len());
    let (d, r) = hits[0];
    (
        d.date.to_string(),
        r.start_local[11..16].to_string(),
        r.end_local[11..16].to_string(),
        r.duration_min,
    )
}

#[test]
fn gold_bx_weekend_places_the_dated_tickets_on_sunday() {
    let Some(cat) = fixture_catalog() else { return };
    let out = run(&cat, &bx_weekend_brief());
    let totals: Vec<(Label, i64)> = out
        .variants
        .iter()
        .map(|v| (v.label, v.cash_total_minor))
        .collect();
    assert_eq!(
        totals,
        vec![(Label::Value, 105_500), (Label::Balanced, 110_000)],
        "warnings: {:?}",
        out.warnings
    );
    let missing: Vec<(Label, MissingReason)> = out
        .missing_labels
        .iter()
        .map(|m| (m.label, m.reason_code))
        .collect();
    assert_eq!(
        missing,
        vec![
            (Label::FlexibleComfort, MissingReason::NoRefundableLodging),
            (Label::InterestLed, MissingReason::NoDistinctChoice),
        ]
    );

    let value = &out.variants[0];
    let mut ids = value.offer_ids.clone();
    ids.sort();
    assert_eq!(
        ids,
        vec![
            "off-bxmd-adm-orchid",
            "off-bxmd-air",
            "off-bxmd-hotel",
            "off-bxmd-meals",
            "off-bxmd-transfer-car"
        ]
    );
    // Ticket "Sunday 11:00 entry" (session_local 2027-04-25T11:00), 75-min visit.
    assert_eq!(
        visit(value, "pl-bx-orchid-show"),
        ("2027-04-25".into(), "11:00".into(), "12:15".into(), 75)
    );

    // Balanced: the wildlife ticket is dated Sunday 10:00 (180 min).
    let balanced = &out.variants[1];
    assert!(
        balanced
            .offer_ids
            .iter()
            .any(|o| o == "off-bxmd-adm-wildlife")
    );
    assert_eq!(
        visit(balanced, "pl-bx-wildlife"),
        ("2027-04-25".into(), "10:00".into(), "13:00".into(), 180)
    );

    // Everything on the Sunday ends before the 14:35 car to LGA for the 17:00 flight.
    for v in &out.variants {
        let sunday = v
            .days
            .iter()
            .find(|d| d.date.to_string() == "2027-04-25")
            .unwrap();
        let car = sunday
            .rows
            .iter()
            .find(|r| r.ref_id.as_deref() == Some("off-bxmd-transfer-car"))
            .expect("transfer to LGA");
        assert_eq!(&car.start_local[11..16], "14:35");
        for r in sunday
            .rows
            .iter()
            .filter(|r| matches!(r.kind, RowKind::Visit | RowKind::Meal))
        {
            assert!(r.end_utc <= car.start_utc, "{} ends after 14:35", r.title);
        }
        for w in sunday.rows.windows(2) {
            assert!(
                w[0].end_utc <= w[1].start_utc,
                "{} overlaps {}",
                w[0].title,
                w[1].title
            );
        }
    }
}

/// Worked catalog with a dated session on the museum ticket.
fn with_session(session: Option<&str>) -> Catalog {
    let mut cat = worked_catalog();
    for o in cat.offers.iter_mut().filter(|o| o.id == "off-adm-museum") {
        if let Some(s) = session {
            o.attributes
                .extra
                .insert("session_local".into(), serde_json::json!(s));
        }
    }
    cat
}

fn schedule(cat: &Catalog) -> Result<tp_domain::schedule::ScheduledPlan, String> {
    let trip = validate_brief(&worked_brief(), today()).unwrap();
    let find = |id: &str| cat.offers.iter().find(|o| o.id == id);
    build_schedule(
        cat,
        &trip,
        &ScheduleInput {
            start: None,
            transport: find("off-air-bos-jfk"),
            transfer: find("off-transfer-car"),
            admission: find("off-adm-museum"),
            lodging: None,
        },
        &BTreeSet::new(),
    )
}

fn museum_row(p: &tp_domain::schedule::ScheduledPlan) -> (String, String) {
    p.days
        .iter()
        .flat_map(|d| d.rows.iter())
        .find(|r| r.kind == RowKind::Visit && r.ref_id.as_deref() == Some("pl-museum-main"))
        .map(|r| (r.start_local.clone(), r.end_local.clone()))
        .expect("museum row")
}

#[test]
fn dated_session_on_the_second_day_moves_the_visit_there() {
    let plan = schedule(&with_session(Some("2027-01-17T09:30"))).unwrap();
    assert_eq!(
        museum_row(&plan),
        ("2027-01-17T09:30".into(), "2027-01-17T10:30".into())
    );
}

#[test]
fn session_outside_the_trip_is_unschedulable() {
    let err = schedule(&with_session(Some("2027-01-20T09:30"))).unwrap_err();
    assert!(err.contains("ticket session 2027-01-20 09:30"), "{err}");
    assert!(
        err.contains("outside the trip dates 2027-01-16 to 2027-01-17"),
        "{err}"
    );

    // Through the planner: no plan uses that ticket; the reason is surfaced as a warning.
    let trip = validate_brief(&worked_brief(), today()).unwrap();
    let out = plan(
        &with_session(Some("2027-01-20T09:30")),
        &trip,
        &PlanOptions {
            now: Some(clock_utc()),
            ..Default::default()
        },
    );
    assert!(
        out.variants
            .iter()
            .all(|v| !v.offer_ids.iter().any(|o| o == "off-adm-museum"))
    );
    assert!(
        out.warnings
            .iter()
            .any(|w| w.code == "unschedulable_combinations"
                && w.message.contains("outside the trip dates")),
        "{:?}",
        out.warnings
    );
}

#[test]
fn session_that_cannot_be_reached_is_unschedulable() {
    // Day one cannot start before 09:00, so an 08:00 entry on 2027-01-16 is missed.
    let err = schedule(&with_session(Some("2027-01-16T08:00"))).unwrap_err();
    assert!(
        err.contains("ticket session 2027-01-16 08:00 cannot be reached in time"),
        "{err}"
    );
}

#[test]
fn undated_admission_is_unchanged() {
    let cat = with_session(None);
    let museum = cat
        .offers
        .iter()
        .find(|o| o.id == "off-adm-museum")
        .unwrap();
    let place = cat.place("pl-museum-main").unwrap();
    assert!(sessions::session_local(museum).is_none());
    assert!(sessions::session_place(place, museum).is_none());
    let plan = schedule(&cat).unwrap();
    assert_eq!(
        museum_row(&plan),
        ("2027-01-16T09:30".into(), "2027-01-16T10:30".into())
    );
    // A session equal to what the place already gives yields the same schedule.
    assert_eq!(
        schedule(&with_session(Some("2027-01-16T09:30"))).unwrap(),
        plan
    );
}

#[test]
fn worked_weekend_is_unchanged() {
    let expected = vec![
        (Label::Value, 99_500),
        (Label::Balanced, 102_500),
        (Label::FlexibleComfort, 105_500),
        (Label::InterestLed, 111_500),
    ];
    let totals = |out: &PlanOutcome| -> Vec<(Label, i64)> {
        out.variants
            .iter()
            .map(|v| (v.label, v.cash_total_minor))
            .collect()
    };
    assert_eq!(totals(&run(&worked_catalog(), &worked_brief())), expected);
    // The fixture worked case carries dated sessions (2027-01-16T09:30) on both tickets.
    let Some(cat) = fixture_catalog() else { return };
    let out = run(&cat, &worked_brief());
    assert_eq!(totals(&out), expected);
    for v in &out.variants {
        assert_eq!(
            visit(v, "pl-museum-main"),
            ("2027-01-16".into(), "09:30".into(), "10:30".into(), 60)
        );
    }
}
