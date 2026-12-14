//! Multi-stop day chains (W04c): a lunch before a fixed evening slot reached over more than one
//! leg, shortest-path choice, a clear reason when no path exists, and determinism.

use std::path::{Path, PathBuf};

use tp_domain::paths::{MAX_LEGS, shortest_path};
use tp_domain::testkit::{clock_utc, today};
use tp_domain::{Catalog, Label, PlanOptions, PlanOutcome, Route, RowKind, plan, validate_brief};

fn fixture_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/nyc/v1")
}

fn catalog() -> Option<Catalog> {
    let dir = fixture_dir();
    if !dir.join("offers.json").exists() {
        eprintln!("skipping: {} not present", dir.display());
        return None;
    }
    Some(Catalog::load(&dir).unwrap())
}

/// Brief of scenario brooklyn/gold-bk-veg-lunch (fixtures/nyc/v1/scenarios/brooklyn.json).
fn veg_lunch_brief() -> tp_domain::TripBrief {
    serde_json::from_value(serde_json::json!({
        "destination": "nyc", "origin": null, "local_only": true,
        "dates": {"start": "2027-03-13", "end": "2027-03-13"},
        "party": {"adults": 2, "child_age_bands": ["6-12"], "rooms": 0},
        "budget": {"currency": "USD", "minor": 30000},
        "required": ["vegetarian_lunch"],
        "preferred": ["slow_pace", "outdoor"],
        "interests": ["occasion"]
    }))
    .unwrap()
}

/// Brief of scenario brooklyn/gold-bk-veg-dinner.
fn veg_dinner_brief() -> tp_domain::TripBrief {
    serde_json::from_value(serde_json::json!({
        "destination": "nyc", "origin": null, "local_only": true,
        "dates": {"start": "2027-03-13", "end": "2027-03-13"},
        "party": {"adults": 2, "child_age_bands": ["6-12"], "rooms": 0},
        "budget": {"currency": "USD", "minor": 30000},
        "required": ["vegetarian_dinner"],
        "preferred": ["slow_pace"],
        "interests": ["occasion"]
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

#[test]
fn gold_veg_lunch_is_feasible_with_lunch_before_the_lantern() {
    let Some(cat) = catalog() else { return };
    let out = run(&cat, &veg_lunch_brief());
    let value = out
        .variants
        .iter()
        .find(|v| v.label == Label::Value)
        .unwrap_or_else(|| panic!("no value variant; warnings: {:?}", out.warnings));
    assert_eq!(value.cash_total_minor, 15_500);
    let mut ids = value.offer_ids.clone();
    ids.sort();
    assert_eq!(
        ids,
        vec![
            "off-bk-adm-lantern",
            "off-bk-meals",
            "off-bk-transfer-subway"
        ]
    );

    let rows: Vec<_> = value.days.iter().flat_map(|d| &d.rows).collect();
    for r in &rows {
        println!("{} {} {:?} {}", r.start_local, r.end_local, r.kind, r.title);
    }
    println!("tradeoffs: {:?}", value.tradeoffs);
    let lunch = rows
        .iter()
        .find(|r| r.kind == RowKind::Meal)
        .expect("lunch row");
    assert_eq!(lunch.ref_id.as_deref(), Some("pl-bk-veg-cafe"));
    assert!(lunch.title.starts_with("Vegetarian lunch"));
    assert!(lunch.start_local.as_str() >= "2027-03-13T11:00");
    assert!(lunch.end_local.as_str() <= "2027-03-13T16:00");
    let lantern = rows
        .iter()
        .find(|r| r.ref_id.as_deref() == Some("pl-bk-lantern") && r.kind == RowKind::Visit)
        .expect("lantern row");
    assert_eq!(lantern.start_local, "2027-03-13T17:00");
    assert!(lunch.end_utc <= lantern.start_utc);

    // Shortest chain cafe -> park -> lantern: each leg has its own buffer and travel row.
    let travel: Vec<&str> = rows
        .iter()
        .filter(|r| r.kind == RowKind::Travel)
        .filter_map(|r| r.ref_id.as_deref())
        .collect();
    assert_eq!(
        travel,
        vec!["rt-bk-veg-park-walk", "rt-bk-park-lantern-subway"]
    );
    let buffers = rows.iter().filter(|r| r.kind == RowKind::Buffer).count();
    assert_eq!(buffers, 2);
    // The park is asked for (outdoor preference), so it becomes a visit on the way.
    assert!(value.stop_ids.iter().any(|s| s == "pl-bk-park"));
    assert_eq!(
        value.stop_ids.first().map(String::as_str),
        Some("pl-bk-veg-cafe")
    );
    assert_eq!(
        value.stop_ids.last().map(String::as_str),
        Some("pl-bk-lantern")
    );
    // Rows never overlap and are in time order.
    for w in rows.windows(2) {
        assert!(
            w[0].end_utc <= w[1].start_utc,
            "{} overlaps {}",
            w[0].title,
            w[1].title
        );
    }
}

#[test]
fn gold_veg_dinner_stays_infeasible() {
    let Some(cat) = catalog() else { return };
    let out = run(&cat, &veg_dinner_brief());
    assert!(out.variants.is_empty());
    assert_eq!(out.missing_labels.len(), 4);
    assert!(out.exclusions.iter().any(|e| e.item_id == "pl-bk-hearth"
        && e.reason_code.as_deref() == Some("required_evidence_missing")));
}

#[test]
fn two_hop_path_picks_the_shortest() {
    let route = |id: &str, a: &str, b: &str, m: i64| Route {
        id: id.into(),
        from_place: a.into(),
        to_place: b.into(),
        mode: "walk".into(),
        minutes: m,
        step_free: Some(true),
        available: true,
        ..Default::default()
    };
    let routes = [
        route("rt-a-slow", "cafe", "hub-a", 30),
        route("rt-a-on", "hub-a", "lantern", 30),
        route("rt-b-fast", "cafe", "hub-b", 10),
        route("rt-b-on", "hub-b", "lantern", 20),
    ];
    let nodes = ["cafe", "hub-a", "hub-b", "lantern"];
    let edge = |a: &str, b: &str| {
        routes.iter().find(|r| {
            (r.from_place == a && r.to_place == b) || (r.from_place == b && r.to_place == a)
        })
    };
    let p = shortest_path("cafe", "lantern", &nodes, MAX_LEGS, edge, |r| {
        r.minutes + 15
    })
    .unwrap();
    assert_eq!(p.route_ids(), vec!["rt-b-fast", "rt-b-on"]);
    assert_eq!(p.minutes, 60);
    assert_eq!(p.legs[0].1, "hub-b");
    // Reversed direction uses the same legs (routes are two-way).
    let back = shortest_path("lantern", "cafe", &nodes, MAX_LEGS, edge, |r| r.minutes).unwrap();
    assert_eq!(back.route_ids(), vec!["rt-b-on", "rt-b-fast"]);
}

#[test]
fn no_path_gives_a_clear_infeasible_reason() {
    let Some(mut cat) = catalog() else { return };
    // Cut the lantern off: no chain of legs links any vegetarian lunch place with it.
    for r in &mut cat.routes {
        if r.from_place == "pl-bk-lantern" || r.to_place == "pl-bk-lantern" {
            r.available = false;
        }
    }
    let out = run(&cat, &veg_lunch_brief());
    assert!(
        out.variants.is_empty(),
        "lunch must never be dropped silently"
    );
    let reasons: Vec<&str> = out
        .warnings
        .iter()
        .filter(|w| w.code == "unschedulable_combinations")
        .map(|w| w.message.as_str())
        .collect();
    assert!(
        reasons
            .iter()
            .any(|m| m.contains("no route of at most 3 legs")
                && m.contains("Riverside Lantern Walk")),
        "reasons: {reasons:?}"
    );
}

#[test]
fn veg_lunch_schedule_is_deterministic() {
    let Some(cat) = catalog() else { return };
    let a = serde_json::to_string(&run(&cat, &veg_lunch_brief()).variants).unwrap();
    let b = serde_json::to_string(&run(&cat, &veg_lunch_brief()).variants).unwrap();
    assert_eq!(a, b);
}
