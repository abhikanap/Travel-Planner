use tp_domain::testkit::{resort_fee_catalog, worked_catalog};
use tp_domain::{Clause, PolicyQuestion, PolicyStatus, answer_policy};

fn ask(offer: Option<&str>, at: Option<&str>) -> PolicyQuestion {
    PolicyQuestion {
        offer_id: offer.map(str::to_string),
        question: "What would it cost to cancel on Friday?".into(),
        scenario_time_local: at.map(str::to_string),
        ..Default::default()
    }
}

#[test]
fn flex_rate_1759_is_free() {
    let a = answer_policy(
        &worked_catalog(),
        &ask(Some("off-hotel-flex"), Some("2027-01-15T17:59")),
    );
    assert_eq!(a.status, PolicyStatus::Supported);
    assert_eq!(a.penalty_minor, Some(0));
    assert_eq!(a.section.as_deref(), Some("Cancellation · refundable room"));
    assert!(
        a.quote
            .as_deref()
            .unwrap()
            .starts_with("Cancel before January 15 at 18:00")
    );
    assert_eq!(a.cutoff_local.as_deref(), Some("2027-01-15T18:00"));
    assert_eq!(a.cutoff_zone.as_deref(), Some("America/New_York"));
    assert_eq!(a.clause_ids, vec!["cl-hotel-flex-cancel"]);
    assert_eq!(a.currency.as_deref(), Some("USD"));
    assert!(a.reason.is_none());
}

#[test]
fn flex_rate_1800_costs_32000() {
    let a = answer_policy(
        &worked_catalog(),
        &ask(Some("off-hotel-flex"), Some("2027-01-15T18:00")),
    );
    assert_eq!(a.status, PolicyStatus::Supported);
    assert_eq!(a.penalty_minor, Some(32_000));
    assert!(a.display.contains("USD 320.00"), "{}", a.display);
}

#[test]
fn std_rate_without_clause_is_unknown_missing_terms() {
    let a = answer_policy(
        &worked_catalog(),
        &ask(Some("off-hotel-std"), Some("2027-01-15T17:59")),
    );
    assert_eq!(a.status, PolicyStatus::Unknown);
    assert_eq!(a.display, "Unknown");
    assert_eq!(a.reason.as_deref(), Some("missing_terms"));
    assert_eq!(a.penalty_minor, None);
    let json = serde_json::to_value(&a).unwrap();
    for k in [
        "status",
        "display",
        "penalty_minor",
        "currency",
        "cutoff_local",
        "cutoff_zone",
        "section",
        "quote",
        "clause_ids",
        "reason",
    ] {
        assert!(json.get(k).is_some(), "missing {k}");
    }
    assert_eq!(json["status"], "unknown");
}

#[test]
fn conflicting_clauses_are_conflict_displayed_unknown() {
    let mut cat = worked_catalog();
    let mut other: Clause = cat.clauses[0].clone();
    other.id = "cl-hotel-flex-cancel-alt".into();
    other.penalty_after_minor = Some(16_000);
    cat.clauses.push(other);
    let a = answer_policy(&cat, &ask(Some("off-hotel-flex"), Some("2027-01-15T18:00")));
    assert_eq!(a.status, PolicyStatus::Conflict);
    assert_eq!(a.display, "Unknown");
    assert_eq!(a.reason.as_deref(), Some("conflicting_terms"));
    assert_eq!(a.penalty_minor, None);
    assert_eq!(a.clause_ids.len(), 2);
    // Missing and conflicting both display Unknown but keep distinct reasons.
    let m = answer_policy(&cat, &ask(Some("off-hotel-std"), Some("2027-01-15T18:00")));
    assert_ne!(m.reason, a.reason);
}

#[test]
fn ambiguous_rate_needs_input() {
    let a = answer_policy(&worked_catalog(), &ask(None, Some("2027-01-15T17:59")));
    assert_eq!(a.status, PolicyStatus::NeedsInput);
    assert_eq!(a.reason.as_deref(), Some("ambiguous_rate"));
    assert_eq!(a.missing_inputs, vec!["rate_class"]);
    assert!(a.display.contains("off-hotel-flex") && a.display.contains("off-hotel-std"));
}

#[test]
fn missing_scenario_time_needs_input_with_cutoff() {
    let a = answer_policy(&worked_catalog(), &ask(Some("off-hotel-flex"), None));
    assert_eq!(a.status, PolicyStatus::NeedsInput);
    assert_eq!(a.missing_inputs, vec!["scenario_time_local"]);
    assert_eq!(a.cutoff_local.as_deref(), Some("2027-01-15T18:00"));
}

#[test]
fn unknown_offer() {
    let a = answer_policy(
        &worked_catalog(),
        &ask(Some("off-nope"), Some("2027-01-15T17:59")),
    );
    assert_eq!(a.status, PolicyStatus::Unknown);
    assert_eq!(a.reason.as_deref(), Some("unknown_offer"));
}

#[test]
fn revision_v2_carries_forward_v1_terms_when_no_v2_clause() {
    let a = answer_policy(
        &resort_fee_catalog(),
        &ask(Some("off-hotel-flex"), Some("2027-01-15T18:00")),
    );
    assert_eq!(a.status, PolicyStatus::Supported);
    assert_eq!(a.penalty_minor, Some(32_000));
}

#[test]
fn scenario_zone_is_respected() {
    // 14:59 in Los Angeles = 17:59 in New York → before cutoff.
    let mut q = ask(Some("off-hotel-flex"), Some("2027-01-15T14:59"));
    q.scenario_zone = Some("America/Los_Angeles".into());
    assert_eq!(answer_policy(&worked_catalog(), &q).penalty_minor, Some(0));
    q.scenario_time_local = Some("2027-01-15T15:00".into());
    assert_eq!(
        answer_policy(&worked_catalog(), &q).penalty_minor,
        Some(32_000)
    );
}
