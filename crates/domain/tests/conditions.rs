//! W04e3: a required condition known to be false (`required_condition_unmet` → `infeasible`)
//! vs unknown evidence (`required_evidence_missing` → `insufficient_evidence`).
//! Eval case gold-si-step-free.

use std::path::{Path, PathBuf};

use tp_domain::testkit::{clock_utc, today, worked_brief, worked_catalog};
use tp_domain::{Catalog, Label, MissingReason, PlanOptions, PlanOutcome, plan, validate_brief};

const GREENBELT: &str = "pl-si-greenbelt";
const GREENBELT_OFFER: &str = "off-si-adm-greenbelt";
const UNMET: &str = "required_condition_unmet";

fn fixture_cat() -> Option<Catalog> {
    let dir: PathBuf = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/nyc/v1");
    if !dir.join("offers.json").exists() {
        eprintln!("skipping: {} not present", dir.display());
        return None;
    }
    Some(Catalog::load(&dir).expect("fixture catalog"))
}

/// Brief of scenarios/staten-island.json case gold-si-step-free.
fn si_brief() -> tp_domain::TripBrief {
    serde_json::from_value(serde_json::json!({
        "destination": "nyc", "origin": null, "local_only": true,
        "dates": {"start": "2027-05-15", "end": "2027-05-15"},
        "party": {"adults": 2, "child_age_bands": ["6-12"], "rooms": 0},
        "budget": {"currency": "USD", "minor": 30000},
        "required": ["step_free"], "preferred": [], "interests": ["outdoor"]
    }))
    .unwrap()
}

fn run(cat: &Catalog, brief: &tp_domain::TripBrief) -> PlanOutcome {
    let trip = validate_brief(brief, today()).expect("valid brief");
    plan(
        cat,
        &trip,
        &PlanOptions {
            run_seed: "w04e3".into(),
            now: Some(clock_utc()),
            ..Default::default()
        },
    )
}

fn codes(out: &PlanOutcome) -> Vec<MissingReason> {
    out.missing_labels.iter().map(|m| m.reason_code).collect()
}

fn exclusion_code<'a>(out: &'a PlanOutcome, id: &str) -> Option<&'a str> {
    out.exclusions
        .iter()
        .find(|e| e.item_id == id)
        .and_then(|e| e.reason_code.as_deref())
}

#[test]
fn gold_si_step_free_known_false_is_infeasible() {
    let Some(cat) = fixture_cat() else { return };
    let out = run(&cat, &si_brief());
    assert!(out.variants.is_empty(), "expected no plan");
    assert_eq!(codes(&out), vec![MissingReason::Infeasible; 4]);
    assert_eq!(exclusion_code(&out, GREENBELT_OFFER), Some(UNMET));
    assert_eq!(out.blocking.len(), 1, "{:?}", out.blocking);
    let b = &out.blocking[0];
    assert_eq!(b.reason_code, UNMET);
    assert_eq!(b.ref_ids, vec![GREENBELT.to_string()]);
    assert_eq!(
        b.message,
        "The only admissions offer fails a required condition known to be false, not missing \
         evidence (off-si-adm-greenbelt at Greenbelt Ranger Trail (fictional) (pl-si-greenbelt): \
         No step-free entry (step_free: false)); nothing else is offered on 2027-05-15"
    );
    let value = &out.missing_labels[0];
    assert_eq!(value.label, Label::Value);
    assert_eq!(value.reason, format!("No feasible plan ({}).", b.message));
    // Surfaced as a wire warning (the eval's blocking_reason check reads warnings).
    let w = out
        .warnings
        .iter()
        .find(|w| w.code == UNMET)
        .expect("warning");
    assert_eq!(w.item_id.as_deref(), Some(GREENBELT));
}

#[test]
fn unknown_step_free_is_still_insufficient_evidence() {
    let Some(mut cat) = fixture_cat() else { return };
    cat.places
        .iter_mut()
        .find(|p| p.id == GREENBELT)
        .unwrap()
        .step_free = None;
    let out = run(&cat, &si_brief());
    assert!(out.variants.is_empty());
    assert_eq!(codes(&out), vec![MissingReason::InsufficientEvidence; 4]);
    assert_eq!(
        exclusion_code(&out, GREENBELT_OFFER),
        Some("required_evidence_missing")
    );
    assert!(out.blocking.is_empty(), "{:?}", out.blocking);
}

#[test]
fn mixed_known_false_and_unknown_is_insufficient_evidence() {
    let Some(mut cat) = fixture_cat() else { return };
    // A second admission on the same day whose place has unknown step-free access.
    let mut other = cat
        .offers
        .iter()
        .find(|o| o.id == GREENBELT_OFFER)
        .cloned()
        .unwrap();
    other.id = "off-si-adm-unknown".into();
    other.attributes.place_id = Some("pl-si-museum".into());
    cat.offers.push(other);
    cat.places
        .iter_mut()
        .find(|p| p.id == "pl-si-museum")
        .unwrap()
        .step_free = None;
    let out = run(&cat, &si_brief());
    assert!(out.variants.is_empty());
    assert_eq!(exclusion_code(&out, GREENBELT_OFFER), Some(UNMET));
    assert_eq!(
        exclusion_code(&out, "off-si-adm-unknown"),
        Some("required_evidence_missing")
    );
    assert_eq!(codes(&out), vec![MissingReason::InsufficientEvidence; 4]);
    assert!(!out.warnings.iter().any(|w| w.code == UNMET));
}

#[test]
fn known_non_vegetarian_menu_is_infeasible() {
    // The only meals offer is tied to a restaurant whose menu is on file without a
    // vegetarian option: a known unmet condition, not missing evidence.
    let mut cat = worked_catalog();
    cat.places
        .iter_mut()
        .find(|p| p.id == "pl-lunch-veg")
        .unwrap()
        .dietary = vec!["halal".into()];
    cat.offers
        .iter_mut()
        .find(|o| o.id == "off-meals-family")
        .unwrap()
        .attributes
        .place_id = Some("pl-lunch-veg".into());
    let out = run(&cat, &worked_brief());
    assert!(out.variants.is_empty());
    assert_eq!(codes(&out), vec![MissingReason::Infeasible; 4]);
    assert_eq!(exclusion_code(&out, "pl-lunch-veg"), Some(UNMET));
    assert_eq!(exclusion_code(&out, "off-meals-family"), Some(UNMET));
    assert_eq!(out.blocking.len(), 1, "{:?}", out.blocking);
    let b = &out.blocking[0];
    assert_eq!(b.ref_ids, vec!["pl-lunch-veg".to_string()]);
    assert!(
        b.message
            .contains("No vegetarian option (dietary on file: halal)"),
        "{}",
        b.message
    );
    assert!(out.missing_labels[0].reason.contains("pl-lunch-veg"));
}

#[test]
fn known_non_vegetarian_lunch_place_is_infeasible_not_insufficient() {
    // Same menu, meals offer not tied to the place: the restaurant is excluded as unmet and
    // the schedule finds no vegetarian lunch; still infeasible.
    let mut cat = worked_catalog();
    cat.places
        .iter_mut()
        .find(|p| p.id == "pl-lunch-veg")
        .unwrap()
        .dietary = vec!["halal".into()];
    let out = run(&cat, &worked_brief());
    assert!(out.variants.is_empty());
    assert_eq!(exclusion_code(&out, "pl-lunch-veg"), Some(UNMET));
    assert_eq!(codes(&out), vec![MissingReason::Infeasible; 4]);
}

#[test]
fn worked_weekend_unchanged() {
    let out = run(&worked_catalog(), &worked_brief());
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
            (Label::InterestLed, 111_500)
        ]
    );
    assert!(out.missing_labels.is_empty());
    assert!(out.blocking.is_empty());
}

#[test]
fn worked_weekend_with_step_free_excludes_unknown_annex_only() {
    // dev-family-step-free: annex step_free null is still evidence-missing, plans unchanged.
    let mut b = worked_brief();
    b.required.push("step_free".into());
    let out = run(&worked_catalog(), &b);
    assert_eq!(out.variants.len(), 4);
    assert_eq!(
        exclusion_code(&out, "pl-museum-annex"),
        Some("required_evidence_missing")
    );
}
