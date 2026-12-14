//! W04b: route availability and step-free legs (eval case gold-bx-step-free).

use std::path::{Path, PathBuf};

use tp_domain::access::{ACCESSIBLE_LEG_UNAVAILABLE, leg_qualifies, parse_blocking};
use tp_domain::testkit::{clock_utc, today, worked_brief};
use tp_domain::{Catalog, Label, MissingReason, PlanOptions, PlanOutcome, plan, validate_brief};

const ACCESSIBLE: &str = "rt-hotel-bx-wildlife-accessible";
const SUBWAY: &str = "rt-hotel-bx-wildlife-subway";
const WILDLIFE: &str = "pl-bx-wildlife";

fn fixture_cat() -> Option<Catalog> {
    let dir: PathBuf = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/nyc/v1");
    if !dir.join("offers.json").exists() {
        eprintln!("skipping: {} not present", dir.display());
        return None;
    }
    Some(Catalog::load(&dir).expect("fixture catalog"))
}

/// Bronx scenario brief (local-only day, 2027-04-10) from scenarios/bronx.json.
fn bronx_brief(required: &[&str], preferred: &[&str]) -> tp_domain::TripBrief {
    serde_json::from_value(serde_json::json!({
        "destination": "nyc", "origin": null, "local_only": true,
        "dates": {"start": "2027-04-10", "end": "2027-04-10"},
        "party": {"adults": 2, "child_age_bands": ["6-12"], "rooms": 0},
        "budget": {"currency": "USD", "minor": 40000},
        "required": required, "preferred": preferred, "interests": ["outdoor"]
    }))
    .unwrap()
}

fn run(cat: &Catalog, brief: &tp_domain::TripBrief) -> PlanOutcome {
    let trip = validate_brief(brief, today()).expect("valid brief");
    plan(
        cat,
        &trip,
        &PlanOptions {
            run_seed: "w04b".into(),
            now: Some(clock_utc()),
            ..Default::default()
        },
    )
}

fn row_refs(out: &PlanOutcome) -> Vec<String> {
    out.variants
        .iter()
        .flat_map(|v| &v.days)
        .flat_map(|d| &d.rows)
        .filter_map(|r| r.ref_id.clone())
        .collect()
}

#[test]
fn gold_bx_step_free_is_infeasible_with_exact_blocking() {
    let Some(cat) = fixture_cat() else { return };
    let out = run(&cat, &bronx_brief(&["step_free"], &[]));
    assert!(out.variants.is_empty(), "expected infeasible");
    assert_eq!(out.blocking.len(), 1, "{:?}", out.blocking);
    let b = &out.blocking[0];
    assert_eq!(b.reason_code, ACCESSIBLE_LEG_UNAVAILABLE);
    assert_eq!(
        b.ref_ids,
        vec![ACCESSIBLE.to_string(), WILDLIFE.to_string()]
    );
    assert!(
        b.message
            .contains("Step-free shuttle connection suspended on 2027-04-10"),
        "{}",
        b.message
    );
    assert!(b.message.contains(SUBWAY), "{}", b.message);
    // Surfaced as a wire warning (the eval's blocking_reason check reads warnings).
    let w = out
        .warnings
        .iter()
        .find(|w| w.code == ACCESSIBLE_LEG_UNAVAILABLE)
        .expect("warning");
    assert_eq!(w.item_id.as_deref(), Some(ACCESSIBLE));
    assert!(w.message.contains(WILDLIFE));
    assert_eq!(out.missing_labels.len(), 4);
    for m in &out.missing_labels {
        assert_eq!(m.reason_code, MissingReason::Infeasible);
        assert!(
            m.reason.contains(ACCESSIBLE_LEG_UNAVAILABLE),
            "{}",
            m.reason
        );
    }
}

#[test]
fn step_free_preferred_uses_subway_with_tradeoff() {
    let Some(cat) = fixture_cat() else { return };
    let out = run(&cat, &bronx_brief(&[], &["step_free"]));
    assert!(!out.variants.is_empty(), "expected feasible");
    assert!(out.blocking.is_empty());
    for v in &out.variants {
        assert!(v.stop_ids.iter().any(|s| s == WILDLIFE));
        let t = v
            .tradeoffs
            .iter()
            .find(|t| t.key == "step_free" && t.text.contains(ACCESSIBLE))
            .unwrap_or_else(|| panic!("no step-free trade-off: {:?}", v.tradeoffs));
        assert!(t.text.contains(SUBWAY), "{}", t.text);
        assert!(t.text.contains("suspended"), "{}", t.text);
    }
    assert!(!row_refs(&out).iter().any(|r| r == ACCESSIBLE));
}

#[test]
fn unavailable_route_is_never_chosen_without_access_needs() {
    let Some(mut cat) = fixture_cat() else { return };
    // The family case (no accessibility needs) still plans and never uses the suspended leg.
    let out = run(&cat, &bronx_brief(&[], &[]));
    assert!(!out.variants.is_empty());
    assert!(!row_refs(&out).iter().any(|r| r == ACCESSIBLE));
    assert!(
        !out.variants
            .iter()
            .flat_map(|v| &v.tradeoffs)
            .any(|t| t.key == "step_free")
    );

    // A faster but unavailable leg between two stops is skipped in favour of the slower one.
    let base = cat
        .routes
        .iter()
        .find(|r| r.id == "rt-bx-wildlife-lunch-walk")
        .expect("lunch walk")
        .clone();
    let mut fast = base.clone();
    fast.id = "rt-test-fast-closed".into();
    fast.minutes = 1;
    fast.available = false;
    fast.unavailable_reason = Some("closed for the test".into());
    let trip = validate_brief(&bronx_brief(&[], &[]), today()).unwrap();
    assert!(!leg_qualifies(&fast, &trip));
    assert!(leg_qualifies(&base, &trip));
    cat.routes.push(fast);
    let out = run(&cat, &bronx_brief(&[], &[]));
    let refs = row_refs(&out);
    assert!(!refs.iter().any(|r| r == "rt-test-fast-closed"));
    assert!(refs.iter().any(|r| r == "rt-bx-wildlife-lunch-walk"));
}

#[test]
fn step_free_unknown_does_not_qualify_when_required() {
    let Some(cat) = fixture_cat() else { return };
    let mut r = cat.routes[0].clone();
    r.available = true;
    r.step_free = None;
    let req = validate_brief(&bronx_brief(&["step_free"], &[]), today()).unwrap();
    let pref = validate_brief(&bronx_brief(&[], &["step_free"]), today()).unwrap();
    assert!(!leg_qualifies(&r, &req));
    assert!(leg_qualifies(&r, &pref));
    r.step_free = Some(true);
    assert!(leg_qualifies(&r, &req));
}

#[test]
fn dev_family_step_free_still_passes() {
    let Some(cat) = fixture_cat() else { return };
    let mut b = worked_brief();
    b.required = vec!["vegetarian_lunch".into(), "step_free".into()];
    let out = run(&cat, &b);
    let totals: Vec<(Label, i64)> = out
        .variants
        .iter()
        .map(|v| (v.label, v.cash_total_minor))
        .collect();
    assert_eq!(
        totals,
        vec![
            (Label::Value, 99_500),
            (Label::Balanced, 102_500),
            (Label::FlexibleComfort, 105_500),
            (Label::InterestLed, 111_500),
        ]
    );
    assert!(out.blocking.is_empty());
    for v in &out.variants {
        assert!(v.exclusions.iter().any(|e| e.item_id == "pl-museum-annex"));
        assert!(!v.stop_ids.iter().any(|s| s == "pl-museum-annex"));
    }
}

#[test]
fn blocking_round_trips_through_schedule_failure_string() {
    let b = tp_domain::Blocking {
        reason_code: ACCESSIBLE_LEG_UNAVAILABLE.into(),
        ref_ids: vec![ACCESSIBLE.into(), WILDLIFE.into()],
        message: "x [y]: z".into(),
    };
    assert_eq!(parse_blocking(&b.to_string()), Some(b));
    assert_eq!(parse_blocking("No vegetarian lunch [a]: b"), None);
}
