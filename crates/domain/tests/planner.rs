use std::collections::HashMap;

use tp_domain::testkit::{self, resort_fee_catalog, worked_brief, worked_catalog};
use tp_domain::{
    Catalog, Label, MissingReason, NormalizedTrip, PlanOptions, PlanOutcome, RowKind, plan,
    validate_brief,
};

fn trip_with(f: impl FnOnce(&mut tp_domain::TripBrief)) -> NormalizedTrip {
    let mut b = worked_brief();
    f(&mut b);
    validate_brief(&b, testkit::today()).expect("valid brief")
}

fn run(cat: &Catalog, trip: &NormalizedTrip) -> PlanOutcome {
    plan(
        cat,
        trip,
        &PlanOptions {
            run_seed: "seed-1".into(),
            ..Default::default()
        },
    )
}

fn totals(out: &PlanOutcome) -> Vec<(Label, i64)> {
    out.variants
        .iter()
        .map(|v| (v.label, v.cash_total_minor))
        .collect()
}

#[test]
fn worked_case_four_labels_at_cap_120000() {
    let out = run(&worked_catalog(), &trip_with(|_| {}));
    assert_eq!(
        totals(&out),
        vec![
            (Label::Value, 99_500),
            (Label::Balanced, 102_500),
            (Label::FlexibleComfort, 105_500),
            (Label::InterestLed, 111_500)
        ]
    );
    assert!(out.missing_labels.is_empty());
    let ranks: Vec<u32> = out.variants.iter().map(|v| v.rank).collect();
    assert_eq!(ranks, vec![1, 2, 3, 4]);
    let v = &out.variants[0];
    assert_eq!(
        v.offer_ids,
        [
            "off-air-bos-jfk",
            "off-hotel-std",
            "off-meals-family",
            "off-transfer-subway",
            "off-adm-museum"
        ]
    );
    let flex = &out.variants[2];
    assert!(flex.offer_ids.contains(&"off-hotel-flex".to_string()));
    assert!(
        out.variants[1]
            .offer_ids
            .contains(&"off-transfer-car".to_string())
    );
    assert!(
        out.variants[3]
            .offer_ids
            .contains(&"off-adm-museum-program".to_string())
    );
}

#[test]
fn hold_is_separate_from_cash() {
    let out = run(&worked_catalog(), &trip_with(|_| {}));
    let flex = out
        .variants
        .iter()
        .find(|v| v.label == Label::FlexibleComfort)
        .unwrap();
    assert_eq!(flex.cash_total_minor, 105_500);
    assert_eq!(flex.holds_total_minor, 10_000);
    let hold = flex
        .cost_lines
        .iter()
        .find(|l| l.offer_id == "off-hold-flex")
        .expect("hold line");
    assert!(!hold.included_in_cash);
    assert_eq!(hold.parent_line_id.as_deref(), Some("ln-off-hotel-flex"));
    let cash: i64 = flex
        .cost_lines
        .iter()
        .filter(|l| l.included_in_cash)
        .map(|l| l.party_total_minor)
        .sum();
    assert_eq!(cash, flex.cash_total_minor);
    for v in &out.variants {
        if v.label != Label::FlexibleComfort {
            assert_eq!(v.holds_total_minor, 0);
        }
    }
}

#[test]
fn cost_lines_sorted_by_total_then_checked_then_id() {
    let out = run(&worked_catalog(), &trip_with(|_| {}));
    for v in &out.variants {
        let totals: Vec<i64> = v.cost_lines.iter().map(|l| l.party_total_minor).collect();
        let mut sorted = totals.clone();
        sorted.sort();
        assert_eq!(totals, sorted);
    }
}

#[test]
fn cap_100000_only_value_and_three_over_cap() {
    let out = run(&worked_catalog(), &trip_with(|b| b.budget.minor = 100_000));
    assert_eq!(totals(&out), vec![(Label::Value, 99_500)]);
    let missing: Vec<(Label, MissingReason)> = out
        .missing_labels
        .iter()
        .map(|m| (m.label, m.reason_code))
        .collect();
    assert_eq!(
        missing,
        vec![
            (Label::Balanced, MissingReason::OverCap),
            (Label::FlexibleComfort, MissingReason::OverCap),
            (Label::InterestLed, MissingReason::OverCap)
        ]
    );
    let json = serde_json::to_value(&out.missing_labels[0]).unwrap();
    assert_eq!(json["reason_code"], "over_cap");
    assert_eq!(json["label"], "balanced");
    assert!(
        out.missing_labels[0].reason.contains("USD 1,025.00"),
        "{}",
        out.missing_labels[0].reason
    );
    // Each reason names the plan its own label rule would pick (found in integration, 16:5x):
    // Interest-led prefers the museum program (1,115), not the cheapest over-cap plan (1,025).
    let reasons: Vec<&str> = out
        .missing_labels
        .iter()
        .map(|m| m.reason.as_str())
        .collect();
    assert!(reasons[1].contains("USD 1,055.00"), "{}", reasons[1]);
    assert!(reasons[2].contains("USD 1,115.00"), "{}", reasons[2]);
}

#[test]
fn exactly_at_cap_is_included() {
    let out = run(&worked_catalog(), &trip_with(|b| b.budget.minor = 105_500));
    assert_eq!(
        totals(&out),
        vec![
            (Label::Value, 99_500),
            (Label::Balanced, 102_500),
            (Label::FlexibleComfort, 105_500)
        ]
    );
    assert_eq!(out.missing_labels.len(), 1);
    assert_eq!(out.missing_labels[0].label, Label::InterestLed);
    assert_eq!(out.missing_labels[0].reason_code, MissingReason::OverCap);
    let out = run(&worked_catalog(), &trip_with(|b| b.budget.minor = 99_500));
    assert_eq!(totals(&out), vec![(Label::Value, 99_500)]);
    let out = run(&worked_catalog(), &trip_with(|b| b.budget.minor = 99_499));
    assert!(out.variants.is_empty());
    assert!(
        out.missing_labels
            .iter()
            .all(|m| m.reason_code == MissingReason::OverCap)
    );
}

#[test]
fn resort_fee_revision_gives_107500_for_flexible() {
    let out = run(&resort_fee_catalog(), &trip_with(|_| {}));
    assert_eq!(
        totals(&out),
        vec![
            (Label::Value, 99_500),
            (Label::Balanced, 102_500),
            (Label::FlexibleComfort, 107_500),
            (Label::InterestLed, 111_500)
        ]
    );
    let flex = &out.variants[2];
    let fee = flex
        .cost_lines
        .iter()
        .find(|l| l.offer_id == "off-fee-resort-flex")
        .expect("fee line");
    assert!(fee.included_in_cash);
    assert_eq!(fee.parent_line_id.as_deref(), Some("ln-off-hotel-flex"));
    // Pinning version 1 (a saved selection's snapshot) keeps the old amount.
    let pins = HashMap::from([("off-hotel-flex".to_string(), 1u32)]);
    let old = plan(
        &resort_fee_catalog(),
        &trip_with(|_| {}),
        &PlanOptions {
            offer_versions: Some(pins),
            ..Default::default()
        },
    );
    assert_eq!(old.variants[2].cash_total_minor, 105_500);
    // A frozen clock before the revision was checked also sees the old amount.
    let asof = plan(
        &resort_fee_catalog(),
        &trip_with(|_| {}),
        &PlanOptions {
            now: Some(testkit::clock_utc()),
            ..Default::default()
        },
    );
    assert_eq!(asof.variants[2].cash_total_minor, 105_500);
}

#[test]
fn variants_are_pairwise_distinct() {
    for cap in [120_000, 200_000] {
        let out = run(&worked_catalog(), &trip_with(|b| b.budget.minor = cap));
        for (i, a) in out.variants.iter().enumerate() {
            for b in &out.variants[i + 1..] {
                let mut ao = a.offer_ids.clone();
                ao.sort();
                let mut bo = b.offer_ids.clone();
                bo.sort();
                let mut as_ = a.stop_ids.clone();
                as_.sort();
                let mut bs = b.stop_ids.clone();
                bs.sort();
                assert!(
                    ao != bo || as_ != bs,
                    "{:?} duplicates {:?}",
                    a.label,
                    b.label
                );
            }
        }
    }
}

#[test]
fn duplicate_only_and_no_qualifying_reasons() {
    let mut cat = worked_catalog();
    cat.offers.retain(|o| {
        ![
            "off-hotel-flex",
            "off-hold-flex",
            "off-transfer-car",
            "off-adm-museum-program",
        ]
        .contains(&o.id.as_str())
    });
    let out = run(&cat, &trip_with(|_| {}));
    assert_eq!(totals(&out), vec![(Label::Value, 99_500)]);
    let m: HashMap<Label, MissingReason> = out
        .missing_labels
        .iter()
        .map(|m| (m.label, m.reason_code))
        .collect();
    assert_eq!(m[&Label::Balanced], MissingReason::NoDistinctChoice);
    assert_eq!(
        m[&Label::FlexibleComfort],
        MissingReason::NoRefundableLodging
    );
    assert_eq!(m[&Label::InterestLed], MissingReason::NoDistinctChoice);
    let json = serde_json::to_value(&out.missing_labels).unwrap();
    assert_eq!(json[0]["reason_code"], "no_distinct_choice");
    assert_eq!(json[1]["reason_code"], "no_refundable_lodging");
}

#[test]
fn flexible_requires_refundable_with_clause() {
    let mut cat = worked_catalog();
    cat.clauses.clear();
    let out = run(&cat, &trip_with(|_| {}));
    let m = out
        .missing_labels
        .iter()
        .find(|m| m.label == Label::FlexibleComfort)
        .expect("missing flexible");
    assert_eq!(m.reason_code, MissingReason::NoRefundableLodging);
}

#[test]
fn step_free_unknown_annex_excluded() {
    let out = run(
        &worked_catalog(),
        &trip_with(|b| b.required.push("step_free".into())),
    );
    assert_eq!(out.variants.len(), 4);
    let ex = out
        .exclusions
        .iter()
        .find(|e| e.item_id == "pl-museum-annex")
        .expect("annex excluded");
    assert_eq!(ex.reason, "Step-free entry unverified");
    for v in &out.variants {
        assert!(!v.stop_ids.contains(&"pl-museum-annex".to_string()));
        assert!(v.exclusions.iter().any(|e| e.item_id == "pl-museum-annex"));
    }
    // Without the requirement the annex may be scheduled and nothing is excluded.
    let out = run(&worked_catalog(), &trip_with(|_| {}));
    assert!(out.exclusions.is_empty());
}

#[test]
fn admission_at_unverified_place_is_excluded_when_required() {
    let mut cat = worked_catalog();
    cat.places
        .iter_mut()
        .find(|p| p.id == "pl-museum-main")
        .unwrap()
        .step_free = None;
    let out = run(&cat, &trip_with(|b| b.required.push("step_free".into())));
    assert!(
        out.exclusions
            .iter()
            .any(|e| e.item_id == "off-adm-museum" && e.reason == "Step-free entry unverified")
    );
    assert!(
        out.variants
            .iter()
            .all(|v| !v.offer_ids.iter().any(|o| o.starts_with("off-adm-museum")))
    );
}

#[test]
fn preferred_step_free_is_a_tradeoff_not_exclusion() {
    let out = run(
        &worked_catalog(),
        &trip_with(|b| b.preferred.push("step_free".into())),
    );
    assert!(out.exclusions.is_empty());
    let any_tradeoff = out
        .variants
        .iter()
        .any(|v| v.tradeoffs.iter().any(|t| t.key == "step_free"));
    assert!(
        any_tradeoff,
        "annex scheduled with unknown access should yield a trade-off"
    );
}

#[test]
fn vegetarian_lunch_required_but_absent_is_infeasible() {
    let mut cat = worked_catalog();
    cat.places
        .iter_mut()
        .find(|p| p.id == "pl-lunch-veg")
        .unwrap()
        .dietary = vec!["halal".into()];
    let out = run(&cat, &trip_with(|_| {}));
    assert!(out.variants.is_empty());
    assert_eq!(out.missing_labels.len(), 4);
    assert!(
        out.missing_labels
            .iter()
            .all(|m| m.reason_code == MissingReason::Infeasible)
    );
    assert!(
        out.missing_labels[0]
            .reason
            .to_lowercase()
            .contains("vegetarian"),
        "{}",
        out.missing_labels[0].reason
    );
}

#[test]
fn vegetarian_lunch_with_unknown_dietary_is_insufficient_evidence() {
    let mut cat = worked_catalog();
    cat.places
        .iter_mut()
        .find(|p| p.id == "pl-lunch-veg")
        .unwrap()
        .dietary = vec![];
    let out = run(&cat, &trip_with(|_| {}));
    assert!(out.variants.is_empty());
    assert!(
        out.missing_labels
            .iter()
            .all(|m| m.reason_code == MissingReason::InsufficientEvidence)
    );
    let ex = out
        .exclusions
        .iter()
        .find(|e| e.item_id == "pl-lunch-veg")
        .unwrap();
    assert_eq!(ex.reason_code.as_deref(), Some("required_evidence_missing"));
}

#[test]
fn lodging_below_party_size_is_excluded() {
    let mut cat = worked_catalog();
    cat.offers
        .iter_mut()
        .find(|o| o.id == "off-hotel-std")
        .unwrap()
        .attributes
        .max_occupancy = Some(2);
    let out = run(&cat, &trip_with(|_| {}));
    assert!(out.exclusions.iter().any(
        |e| e.item_id == "off-hotel-std" && e.reason_code.as_deref() == Some("over_occupancy")
    ));
    assert!(
        out.variants
            .iter()
            .all(|v| !v.offer_ids.contains(&"off-hotel-std".to_string()))
    );
}

#[test]
fn offers_for_other_dates_or_party_are_not_in_the_search() {
    let mut cat = worked_catalog();
    let mut other = cat
        .offers
        .iter()
        .find(|o| o.id == "off-hotel-std")
        .cloned()
        .unwrap();
    other.id = "off-hotel-cheap-other-party".into();
    other.party_total_minor = 1_000;
    other.party.as_mut().unwrap().adults = 1;
    cat.offers.push(other);
    let out = run(&cat, &trip_with(|_| {}));
    assert_eq!(out.variants[0].cash_total_minor, 99_500);
    assert!(
        out.exclusions.is_empty(),
        "non-members are silently out of scope"
    );
}

#[test]
fn model_ranking_reorders_only_eligible_candidates() {
    let cat = worked_catalog();
    let trip = trip_with(|_| {});
    let base = run(&cat, &trip);
    // A distinct, eligible, under-cap balanced candidate other than the default.
    let alt = base
        .candidates
        .iter()
        .find(|c| {
            c.within_cap
                && c.offer_ids.contains(&"off-hotel-flex".to_string())
                && c.offer_ids.contains(&"off-transfer-car".to_string())
                && c.offer_ids.contains(&"off-adm-museum".to_string())
        })
        .expect("alt candidate");
    let mut ranking = HashMap::new();
    ranking.insert(Label::Balanced, alt.candidate_id.clone());
    ranking.insert(Label::InterestLed, "cand-does-not-exist".to_string());
    let out = plan(
        &cat,
        &trip,
        &PlanOptions {
            run_seed: "seed-1".into(),
            model_ranking: Some(ranking),
            ..Default::default()
        },
    );
    let bal = out
        .variants
        .iter()
        .find(|v| v.label == Label::Balanced)
        .unwrap();
    assert_eq!(bal.cash_total_minor, 108_500);
    assert!(!bal.fallback);
    let il = out
        .variants
        .iter()
        .find(|v| v.label == Label::InterestLed)
        .unwrap();
    assert!(il.fallback);
    assert_eq!(il.cash_total_minor, 111_500);
    assert!(
        out.model_notes
            .iter()
            .any(|n| n.label == Label::InterestLed && !n.accepted)
    );

    // Over-cap candidate is rejected.
    let over = base
        .candidates
        .iter()
        .find(|c| !c.within_cap)
        .map(|c| c.candidate_id.clone());
    if let Some(over) = over {
        let out = plan(
            &cat,
            &trip_with(|b| b.budget.minor = 100_000),
            &PlanOptions {
                model_ranking: Some(HashMap::from([(Label::Value, over)])),
                ..Default::default()
            },
        );
        assert_eq!(out.variants[0].cash_total_minor, 99_500);
        assert!(out.variants[0].fallback);
    }
}

#[test]
fn variant_ids_deterministic_by_seed() {
    let cat = worked_catalog();
    let trip = trip_with(|_| {});
    let a = run(&cat, &trip);
    let b = run(&cat, &trip);
    let c = plan(
        &cat,
        &trip,
        &PlanOptions {
            run_seed: "seed-2".into(),
            ..Default::default()
        },
    );
    let ids = |o: &PlanOutcome| {
        o.variants
            .iter()
            .map(|v| v.variant_id.clone())
            .collect::<Vec<_>>()
    };
    assert_eq!(ids(&a), ids(&b));
    assert_ne!(ids(&a), ids(&c));
    for id in ids(&a) {
        assert_eq!(id.len(), 36);
        assert_eq!(&id[14..15], "8");
    }
    assert_eq!(a, b, "whole outcome is deterministic");
}

#[test]
fn stage_counts_cover_stages() {
    let out = run(&worked_catalog(), &trip_with(|_| {}));
    let stages: Vec<&str> = out.stage_counts.iter().map(|s| s.stage.as_str()).collect();
    assert_eq!(
        stages,
        ["research", "eligibility", "scheduling", "validation"]
    );
    let sched = &out.stage_counts[2];
    assert_eq!(sched.candidates, 8); // 1 air × 2 hotels × 1 meals × 2 transfers × 2 admissions
    assert_eq!(out.stage_counts[3].accepted, 4);
}

#[test]
fn variant_wire_json_field_names() {
    let out = run(&worked_catalog(), &trip_with(|_| {}));
    let v = serde_json::to_value(&out.variants[2]).unwrap();
    for k in [
        "variant_id",
        "label",
        "rank",
        "cash_total_minor",
        "holds_total_minor",
        "currency",
        "offer_ids",
        "stop_ids",
        "cost_lines",
        "days",
        "tradeoffs",
        "exclusions",
        "fallback",
    ] {
        assert!(v.get(k).is_some(), "missing {k}");
    }
    assert_eq!(v["label"], "flexible_comfort");
    let line = &v["cost_lines"][0];
    for k in [
        "line_id",
        "offer_id",
        "type",
        "title",
        "party_total_minor",
        "currency",
        "price_label",
        "checked_at",
        "expires_at",
        "local_zone",
        "supplier_url",
        "included_in_cash",
        "parent_line_id",
    ] {
        assert!(line.get(k).is_some(), "missing line {k}");
    }
    let row = &v["days"][0]["rows"][0];
    for k in [
        "start_local",
        "end_local",
        "timezone",
        "start_utc",
        "end_utc",
        "duration_min",
        "kind",
        "title",
        "ref_id",
        "source_id",
        "maps_url",
    ] {
        assert!(row.get(k).is_some(), "missing row {k}");
    }
    assert_eq!(v["days"][0]["date"], "2027-01-16");
    let hold = v["cost_lines"]
        .as_array()
        .unwrap()
        .iter()
        .find(|l| l["offer_id"] == "off-hold-flex")
        .unwrap();
    assert_eq!(hold["price_label"], "refundable_hold");
    assert_eq!(hold["type"], "hold");
}

#[test]
fn local_only_trip_needs_no_transport() {
    let trip = trip_with(|b| {
        b.origin = None;
        b.local_only = true;
    });
    let out = run(&worked_catalog(), &trip);
    assert_eq!(out.variants[0].cash_total_minor, 99_500 - 45_000);
    assert!(
        out.variants
            .iter()
            .all(|v| !v.offer_ids.contains(&"off-air-bos-jfk".to_string()))
    );
    let day = &out.variants[0].days[0];
    assert!(day.rows.iter().any(|r| r.kind == RowKind::Visit));
}
