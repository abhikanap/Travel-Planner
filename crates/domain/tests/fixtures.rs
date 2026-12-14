//! Catalog loader tests: a round-trip through JSON files in the 000 §3 layout, tolerance of
//! unknown fields, and (if present) the real `fixtures/nyc/v1` catalog from W02a.

use std::path::{Path, PathBuf};

use tp_domain::testkit::{clock_utc, today, worked_brief, worked_catalog};
use tp_domain::{
    Catalog, Label, MissingReason, PlanOptions, PolicyQuestion, PolicyStatus, answer_policy, plan,
    validate_brief,
};

fn fixture_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/nyc/v1")
}

fn tmp_dir(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("tp-domain-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn totals(cat: &Catalog, cap: i64, opts: &PlanOptions) -> Vec<(Label, i64)> {
    let mut b = worked_brief();
    b.budget.minor = cap;
    let trip = validate_brief(&b, today()).unwrap();
    plan(cat, &trip, opts)
        .variants
        .iter()
        .map(|v| (v.label, v.cash_total_minor))
        .collect()
}

const EXPECTED: [(Label, i64); 4] = [
    (Label::Value, 99_500),
    (Label::Balanced, 102_500),
    (Label::FlexibleComfort, 105_500),
    (Label::InterestLed, 111_500),
];

#[test]
fn load_roundtrip_with_extra_fields() {
    let cat = worked_catalog();
    let dir = tmp_dir("roundtrip");
    let write = |name: &str, v: serde_json::Value| {
        std::fs::write(dir.join(name), serde_json::to_string_pretty(&v).unwrap()).unwrap()
    };
    // Add unknown fields to every record to prove tolerance.
    let tag = |v: serde_json::Value| -> serde_json::Value {
        let mut arr = v.as_array().unwrap().clone();
        for r in &mut arr {
            r.as_object_mut().unwrap().insert(
                "x_unknown_field".into(),
                serde_json::json!({"nested": true}),
            );
        }
        serde_json::Value::Array(arr)
    };
    write(
        "offers.json",
        tag(serde_json::to_value(&cat.offers).unwrap()),
    );
    write(
        "places.json",
        tag(serde_json::to_value(&cat.places).unwrap()),
    );
    write(
        "routes.json",
        tag(serde_json::to_value(&cat.routes).unwrap()),
    );
    write(
        "clauses.json",
        tag(serde_json::to_value(&cat.clauses).unwrap()),
    );
    write(
        "sources.json",
        tag(serde_json::to_value(&cat.sources).unwrap()),
    );
    write(
        "manifest.json",
        serde_json::to_value(&cat.manifest).unwrap(),
    );
    let loaded = Catalog::load(&dir).unwrap();
    assert_eq!(loaded.offers.len(), cat.offers.len());
    assert_eq!(
        loaded.manifest.as_ref().unwrap().clock_utc(),
        Some(clock_utc())
    );
    assert_eq!(
        totals(&loaded, 120_000, &PlanOptions::default()),
        EXPECTED.to_vec()
    );
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn load_reports_missing_required_file() {
    let dir = tmp_dir("missing");
    let err = Catalog::load(&dir).unwrap_err();
    assert!(format!("{err:#}").contains("offers.json"));
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn real_fixtures_nyc_v1() {
    let dir = fixture_dir();
    if !dir.join("offers.json").exists() {
        println!(
            "NOTE: {} not present; skipping real-fixture test",
            dir.display()
        );
        return;
    }
    let cat = Catalog::load(&dir).expect("load fixtures/nyc/v1");
    let m = cat.manifest.as_ref().expect("manifest");
    println!(
        "loaded {}: {} offers, {} places, {} routes, {} clauses, {} sources, {} revisions, {} scenarios",
        m.id,
        cat.offers.len(),
        cat.places.len(),
        cat.routes.len(),
        cat.clauses.len(),
        cat.sources.len(),
        cat.revisions.len(),
        cat.scenarios.len()
    );
    let now = m.clock_utc().expect("clock");
    let opts = PlanOptions {
        run_seed: "fixture".into(),
        now: Some(now),
        ..Default::default()
    };

    let t = totals(&cat, 120_000, &opts);
    println!("cap 120000 (base catalog): {t:?}");
    assert_eq!(t, EXPECTED.to_vec());

    let mut b = worked_brief();
    b.budget.minor = 100_000;
    let trip = validate_brief(&b, today()).unwrap();
    let out = plan(&cat, &trip, &opts);
    println!(
        "cap 100000: variants {:?}; missing {:?}",
        out.variants
            .iter()
            .map(|v| (v.label, v.cash_total_minor))
            .collect::<Vec<_>>(),
        out.missing_labels
            .iter()
            .map(|m| (m.label, m.reason_code))
            .collect::<Vec<_>>()
    );
    assert_eq!(out.variants.len(), 1);
    assert!(
        out.missing_labels
            .iter()
            .all(|m| m.reason_code == MissingReason::OverCap)
    );

    // Revision v2 (resort fee) seen by a new run whose clock is after the revision.
    let rev = cat.with_revisions();
    let later = PlanOptions {
        run_seed: "fixture-rev".into(),
        ..Default::default()
    };
    let t = totals(&rev, 120_000, &later);
    println!("cap 120000 (with revisions, latest versions): {t:?}");
    assert_eq!(t[2], (Label::FlexibleComfort, 107_500));
    // Same catalog at the frozen clock still prices version 1.
    let t = totals(&rev, 120_000, &opts);
    println!("cap 120000 (with revisions, frozen clock): {t:?}");
    assert_eq!(t[2], (Label::FlexibleComfort, 105_500));

    // Step-free required excludes the annex.
    let mut b = worked_brief();
    b.required.push("step_free".into());
    let trip = validate_brief(&b, today()).unwrap();
    let out = plan(&cat, &trip, &opts);
    let annex = out
        .exclusions
        .iter()
        .find(|e| e.item_id == "pl-museum-annex");
    println!("step_free required: exclusions {:?}", out.exclusions);
    assert_eq!(
        annex.map(|e| e.reason.as_str()),
        Some("Step-free entry unverified")
    );
    assert!(
        out.variants
            .iter()
            .all(|v| !v.stop_ids.contains(&"pl-museum-annex".to_string()))
    );

    // Policy answers on the real clauses.
    let q = |offer: &str, at: &str| PolicyQuestion {
        offer_id: Some(offer.into()),
        question: "cancel on Friday?".into(),
        scenario_time_local: Some(at.into()),
        ..Default::default()
    };
    let a = answer_policy(&cat, &q("off-hotel-flex", "2027-01-15T17:59"));
    println!(
        "policy flex 17:59: {:?} {:?} {:?}",
        a.status, a.penalty_minor, a.clause_ids
    );
    assert_eq!(
        (a.status, a.penalty_minor),
        (PolicyStatus::Supported, Some(0))
    );
    let a = answer_policy(&cat, &q("off-hotel-flex", "2027-01-15T18:00"));
    println!("policy flex 18:00: {:?} {:?}", a.status, a.penalty_minor);
    assert_eq!(
        (a.status, a.penalty_minor),
        (PolicyStatus::Supported, Some(32_000))
    );
    let a = answer_policy(&cat, &q("off-hotel-std", "2027-01-15T17:59"));
    println!("policy std: {:?} {:?}", a.status, a.reason);
    assert_eq!(
        (a.status, a.reason.as_deref()),
        (PolicyStatus::Unknown, Some("missing_terms"))
    );
    let a = answer_policy(&cat, &q("off-qn-air-saver", "2027-02-11T07:00"));
    println!(
        "policy air saver (conflict group): {:?} {:?} {:?}",
        a.status, a.reason, a.clause_ids
    );
    assert_eq!(a.status, PolicyStatus::Conflict);
    let a = answer_policy(&rev, &q("off-hotel-flex", "2027-01-15T18:00"));
    println!(
        "policy flex v2 18:00: {:?} {:?} {:?}",
        a.status, a.penalty_minor, a.clause_ids
    );
    assert_eq!(a.clause_ids, vec!["cl-hotel-flex-cancel-v2"]);

    // Every variant passes the contract cross-field rules we can check here.
    let trip = validate_brief(&worked_brief(), today()).unwrap();
    let out = plan(&cat, &trip, &opts);
    for v in &out.variants {
        let line_ids: std::collections::BTreeSet<&str> =
            v.cost_lines.iter().map(|l| l.offer_id.as_str()).collect();
        let offer_ids: std::collections::BTreeSet<&str> =
            v.offer_ids.iter().map(String::as_str).collect();
        assert_eq!(line_ids, offer_ids);
        assert!(v.days.iter().all(|d| !d.rows.is_empty()));
    }
    let day1: Vec<String> = out.variants[0].days[0]
        .rows
        .iter()
        .map(|r| {
            format!(
                "{}-{} {:?} {}",
                &r.start_local[11..],
                &r.end_local[11..],
                r.kind,
                r.title
            )
        })
        .collect();
    println!("value day 1:\n  {}", day1.join("\n  "));
}

/// Brooklyn scenario brief (local-only day, 2027-03-13) from fixtures/nyc/v1/scenarios.
fn brooklyn_dinner_brief(required: bool) -> tp_domain::TripBrief {
    let v = serde_json::json!({
        "destination": "nyc", "origin": null, "local_only": true,
        "dates": {"start": "2027-03-13", "end": "2027-03-13"},
        "party": {"adults": 2, "child_age_bands": ["6-12"], "rooms": 0},
        "budget": {"currency": "USD", "minor": 30000},
        "required": if required { vec!["vegetarian_dinner"] } else { vec![] },
        "preferred": if required { vec!["slow_pace"] } else { vec!["slow_pace", "vegetarian_dinner"] },
        "interests": ["occasion"]
    });
    serde_json::from_value(v).unwrap()
}

#[test]
fn required_vegetarian_dinner_is_never_dropped() {
    // Regression (eval case gold-bk-veg-dinner): the only evening dinner place has no
    // dietary evidence, so a required vegetarian dinner makes every combination infeasible.
    let dir = fixture_dir();
    if !dir.join("offers.json").exists() {
        eprintln!("skipping: {} not present", dir.display());
        return;
    }
    let cat = Catalog::load(&dir).unwrap();
    let trip = validate_brief(&brooklyn_dinner_brief(true), today()).unwrap();
    let out = plan(
        &cat,
        &trip,
        &PlanOptions {
            now: Some(clock_utc()),
            ..Default::default()
        },
    );
    for v in &out.variants {
        let has_veg_dinner = v
            .days
            .iter()
            .flat_map(|d| &d.rows)
            .any(|r| r.title.starts_with("Vegetarian dinner"));
        assert!(
            has_veg_dinner,
            "variant {:?} published without the required dinner",
            v.label
        );
    }
    assert!(
        out.variants.is_empty(),
        "expected infeasible, got {} variants",
        out.variants.len()
    );
    assert!(
        out.exclusions.iter().any(|e| e.item_id == "pl-bk-hearth"),
        "hearth should be excluded for missing dietary evidence"
    );
    assert_eq!(out.missing_labels.len(), 4);
}

#[test]
fn preferred_vegetarian_dinner_becomes_a_tradeoff_not_a_failure() {
    let dir = fixture_dir();
    if !dir.join("offers.json").exists() {
        return;
    }
    let cat = Catalog::load(&dir).unwrap();
    let trip = validate_brief(&brooklyn_dinner_brief(false), today()).unwrap();
    let out = plan(
        &cat,
        &trip,
        &PlanOptions {
            now: Some(clock_utc()),
            ..Default::default()
        },
    );
    assert!(
        !out.variants.is_empty(),
        "a preferred dinner must not make the trip infeasible"
    );
    for v in &out.variants {
        let dinner_row = v
            .days
            .iter()
            .flat_map(|d| &d.rows)
            .any(|r| r.title.contains("inner ·"));
        let tradeoff = v.tradeoffs.iter().any(|t| t.key == "vegetarian_dinner");
        assert!(
            dinner_row || tradeoff,
            "{:?}: neither a dinner row nor a trade-off",
            v.label
        );
    }
}
