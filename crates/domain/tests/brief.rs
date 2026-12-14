use chrono::NaiveDate;
use tp_domain::testkit::{today, worked_brief};
use tp_domain::{DatesInput, ErrorCode, FieldError, TripBrief, horizon_last_day, validate_brief};

fn d(s: &str) -> NaiveDate {
    s.parse().unwrap()
}

fn errs(b: &TripBrief) -> Vec<(ErrorCode, String)> {
    match validate_brief(b, today()) {
        Ok(_) => vec![],
        Err(e) => e
            .into_iter()
            .map(|FieldError { code, field, .. }| (code, field))
            .collect(),
    }
}

#[test]
fn worked_brief_normalizes() {
    let t = validate_brief(&worked_brief(), today()).unwrap();
    assert_eq!(t.days, 2);
    assert_eq!(t.nights, 1, "2-day stay = 1 hotel night");
    assert_eq!(t.party.size, 3);
    assert_eq!(t.candidate_starts, vec![d("2027-01-16")]);
    assert_eq!(t.horizon_last_day, d("2027-06-30"));
    assert_eq!(t.timezone, "America/New_York");
}

#[test]
fn horizon_boundary_2027_06_30_ok_2027_07_01_rejected() {
    assert_eq!(horizon_last_day(d("2026-12-13")), d("2027-06-30"));
    let mut b = worked_brief();
    b.dates = DatesInput {
        start: Some(d("2027-06-29")),
        end: Some(d("2027-06-30")),
        ..Default::default()
    };
    assert!(validate_brief(&b, today()).is_ok());
    b.dates.end = Some(d("2027-07-01"));
    assert_eq!(
        errs(&b),
        vec![(ErrorCode::OutsideHorizon, "dates.end".into())]
    );
    let e = validate_brief(&b, today()).unwrap_err();
    let json = serde_json::to_value(&e[0]).unwrap();
    assert_eq!(json["code"], "outside_horizon");
    assert_eq!(json["field"], "dates.end");
    assert_eq!(json["retryable"], false);
    assert!(json["message"].as_str().unwrap().contains("2027-06-30"));
}

#[test]
fn flexible_latest_outside_horizon() {
    let mut b = worked_brief();
    b.dates = DatesInput {
        earliest: Some(d("2027-06-20")),
        latest: Some(d("2027-07-02")),
        days: Some(2),
        ..Default::default()
    };
    assert_eq!(
        errs(&b),
        vec![(ErrorCode::OutsideHorizon, "dates.latest".into())]
    );
}

#[test]
fn flexible_window_enumerates_starts() {
    let mut b = worked_brief();
    b.dates = DatesInput {
        earliest: Some(d("2027-01-15")),
        latest: Some(d("2027-01-18")),
        days: Some(2),
        ..Default::default()
    };
    let t = validate_brief(&b, today()).unwrap();
    assert_eq!(
        t.candidate_starts,
        vec![d("2027-01-15"), d("2027-01-16"), d("2027-01-17")]
    );
    assert_eq!(t.nights, 1);
    b.dates.days = Some(5);
    assert_eq!(
        errs(&b),
        vec![(ErrorCode::InvalidRange, "dates.days".into())]
    );
    b.dates = DatesInput {
        earliest: Some(d("2027-01-01")),
        latest: Some(d("2027-03-01")),
        days: Some(3),
        ..Default::default()
    };
    let t = validate_brief(&b, today()).unwrap();
    assert_eq!(t.candidate_starts.len(), 14);
    assert!(t.starts_truncated);
}

#[test]
fn date_errors() {
    let mut b = worked_brief();
    b.dates.end = Some(d("2027-01-15"));
    assert_eq!(
        errs(&b),
        vec![(ErrorCode::InvalidRange, "dates.end".into())]
    );
    b.dates = DatesInput {
        start: Some(d("2026-12-12")),
        end: Some(d("2026-12-14")),
        ..Default::default()
    };
    assert_eq!(
        errs(&b),
        vec![(ErrorCode::OutsideHorizon, "dates.start".into())]
    );
    b.dates = DatesInput {
        start: Some(d("2027-01-16")),
        end: Some(d("2027-01-17")),
        days: Some(2),
        ..Default::default()
    };
    assert_eq!(
        errs(&b),
        vec![(ErrorCode::ConflictingDates, "dates".into())]
    );
    b.dates = DatesInput::default();
    assert_eq!(errs(&b), vec![(ErrorCode::InvalidRange, "dates".into())]);
    b.dates = DatesInput {
        start: Some(d("2027-01-16")),
        ..Default::default()
    };
    assert_eq!(
        errs(&b),
        vec![(ErrorCode::InvalidRange, "dates.end".into())]
    );
}

#[test]
fn same_day_trip_has_zero_nights() {
    let mut b = worked_brief();
    b.dates.end = b.dates.start;
    let t = validate_brief(&b, today()).unwrap();
    assert_eq!((t.days, t.nights), (1, 0));
}

#[test]
fn origin_destination_party_budget() {
    let mut b = worked_brief();
    b.destination = "rome".into();
    b.origin = None;
    b.party.adults = 0;
    b.budget.minor = 0;
    // All errors are returned, in check_brief order.
    assert_eq!(
        errs(&b),
        vec![
            (ErrorCode::UnsupportedDestination, "destination".into()),
            (ErrorCode::MissingOrigin, "origin".into()),
            (ErrorCode::InconsistentParty, "party.adults".into()),
            (ErrorCode::InvalidBudget, "budget.minor".into()),
        ]
    );
}

#[test]
fn local_only_removes_origin_requirement_and_allows_zero_rooms() {
    let mut b = worked_brief();
    b.origin = None;
    assert_eq!(errs(&b), vec![(ErrorCode::MissingOrigin, "origin".into())]);
    b.local_only = true;
    assert!(errs(&b).is_empty());
    b.party.rooms = 0;
    assert!(errs(&b).is_empty());
    b.local_only = false;
    b.origin = Some("BOS".into());
    assert_eq!(
        errs(&b),
        vec![(ErrorCode::InconsistentParty, "party.rooms".into())]
    );
}

#[test]
fn rooms_must_not_exceed_adults() {
    let mut b = worked_brief();
    b.party.rooms = 3; // 2 adults + 1 child: each room needs an adult
    assert_eq!(
        errs(&b),
        vec![(ErrorCode::InconsistentParty, "party.rooms".into())]
    );
    b.party.rooms = 2;
    assert!(errs(&b).is_empty());
}

#[test]
fn currency_must_be_usd() {
    let mut b = worked_brief();
    b.budget.currency = "EUR".into();
    assert_eq!(
        errs(&b),
        vec![(ErrorCode::InvalidBudget, "budget.currency".into())]
    );
}

#[test]
fn brief_json_roundtrip_matches_wire_example() {
    let json = r#"{"destination":"nyc","origin":"BOS","local_only":false,
 "dates":{"start":"2027-01-16","end":"2027-01-17"},
 "party":{"adults":2,"child_age_bands":["6-12"],"rooms":1},
 "budget":{"currency":"USD","minor":120000},
 "required":["vegetarian_lunch"],"preferred":["museum","slow_pace"],"interests":["museum"]}"#;
    let b: TripBrief = serde_json::from_str(json).unwrap();
    assert_eq!(b, worked_brief());
}
