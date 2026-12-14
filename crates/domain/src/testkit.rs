//! In-code worked-case catalog mirroring `specs/000-interfaces.md` §3 (IDs and amounts),
//! so tests and other packets need not depend on `fixtures/nyc/v1/`.

use chrono::{DateTime, NaiveDate, Utc};

use crate::brief::{Budget, DatesInput, PartyInput, TripBrief};
use crate::catalog::{
    Catalog, Clause, DateSpan, Manifest, Offer, OfferAttributes, OfferKind, OfferParty,
    OpeningWindow, Place, PriceLabel, Route, Source,
};

pub const CLOCK: &str = "2026-12-13T15:00:00-05:00";
pub const ZONE: &str = "America/New_York";

pub fn today() -> NaiveDate {
    NaiveDate::from_ymd_opt(2026, 12, 13).expect("date")
}

pub fn clock_utc() -> DateTime<Utc> {
    DateTime::parse_from_rfc3339(CLOCK)
        .expect("clock")
        .with_timezone(&Utc)
}

fn ts(s: &str) -> DateTime<Utc> {
    DateTime::parse_from_rfc3339(s)
        .expect("ts")
        .with_timezone(&Utc)
}

fn d(s: &str) -> NaiveDate {
    s.parse().expect("date")
}

/// The worked-case brief: BOS → NYC, 2027-01-16..17, 2 adults + 1 child, cap USD 1,200.
pub fn worked_brief() -> TripBrief {
    TripBrief {
        destination: "nyc".into(),
        origin: Some("BOS".into()),
        local_only: false,
        dates: DatesInput {
            start: Some(d("2027-01-16")),
            end: Some(d("2027-01-17")),
            ..Default::default()
        },
        party: PartyInput {
            adults: 2,
            child_age_bands: vec!["6-12".into()],
            rooms: 1,
        },
        budget: Budget {
            currency: "USD".into(),
            minor: 120_000,
        },
        required: vec!["vegetarian_lunch".into()],
        preferred: vec!["museum".into(), "slow_pace".into()],
        interests: vec!["museum".into()],
    }
}

/// Build an offer with worked-case defaults.
pub fn offer(id: &str, kind: OfferKind, total_minor: i64, label: PriceLabel) -> Offer {
    Offer {
        id: id.into(),
        version: 1,
        provider: "Synthetic Provider".into(),
        kind,
        title: id.trim_start_matches("off-").replace('-', " "),
        party_total_minor: total_minor,
        currency: "USD".into(),
        price_label: label,
        checked_at: ts("2026-12-13T14:00:00-05:00"),
        expires_at: Some(ts("2026-12-20T23:59:00-05:00")),
        local_zone: ZONE.into(),
        supplier_url: Some(format!("https://suppliers.example.test/{id}")),
        included_in_cash: true,
        parent_offer_id: None,
        terms_version_id: None,
        dates: Some(DateSpan {
            start: d("2027-01-16"),
            end: d("2027-01-17"),
        }),
        party: Some(OfferParty {
            adults: 2,
            children: 1,
            rooms: 1,
        }),
        attributes: OfferAttributes::default(),
        source_id: Some("src-synthetic-offers".into()),
    }
}

fn open_both(open: &str, close: &str) -> Vec<OpeningWindow> {
    ["2027-01-16", "2027-01-17"]
        .iter()
        .map(|day| OpeningWindow {
            date: d(day),
            open: open.into(),
            close: close.into(),
        })
        .collect()
}

fn place(id: &str, name: &str, category: &str, dur: i64) -> Place {
    Place {
        id: id.into(),
        name: name.into(),
        borough: Some("Manhattan".into()),
        category: category.into(),
        setting: Some("indoor".into()),
        duration_min: Some(dur),
        reservation: Some("not_required".into()),
        cost_basis: Some("party".into()),
        cost_minor: Some(0),
        step_free: Some(true),
        maps_query: Some(format!("{name}, Manhattan, New York")),
        source_id: Some("src-synthetic-places".into()),
        ..Default::default()
    }
}

/// The worked-case catalog (000 §3 seed table, clause, places and routes).
pub fn worked_catalog() -> Catalog {
    use OfferKind::*;
    use PriceLabel::*;
    let mut air = offer("off-air-bos-jfk", Transport, 45_000, Quote);
    air.title = "Round-trip flight BOS–JFK".into();
    air.attributes.depart_local = Some("2027-01-16T06:00".into());
    air.attributes.arrive_local = Some("2027-01-16T07:30".into());
    air.attributes.return_depart_local = Some("2027-01-17T18:00".into());
    air.attributes.airport = Some("JFK".into());

    let mut std = offer("off-hotel-std", Lodging, 26_000, Quote);
    std.title = "Standard room, one night incl. fees".into();
    std.attributes.refundable = None;
    std.attributes.comfort = Some(3);
    std.attributes.max_occupancy = Some(3);

    let mut flex = offer("off-hotel-flex", Lodging, 32_000, Quote);
    flex.title = "Refundable room, one night".into();
    flex.attributes.refundable = Some(true);
    flex.attributes.comfort = Some(4);
    flex.terms_version_id = Some("terms-hotel-flex-v1".into());

    let mut hold = offer("off-hold-flex", Hold, 10_000, RefundableHold);
    hold.title = "Refundable hold for the flexible room".into();
    hold.included_in_cash = false;
    hold.parent_offer_id = Some("off-hotel-flex".into());

    let mut meals = offer("off-meals-family", Meals, 15_000, Estimate);
    meals.title = "Family meals estimate".into();

    let mut subway = offer("off-transfer-subway", Transfers, 6_000, Quote);
    subway.title = "Subway and AirTrain transfers".into();
    subway.attributes.transfer_minutes = Some(90);
    let mut car = offer("off-transfer-car", Transfers, 9_000, Quote);
    car.title = "Car transfers".into();
    car.attributes.transfer_minutes = Some(40);

    let mut museum = offer("off-adm-museum", Admissions, 7_500, Quote);
    museum.title = "Museum general admission".into();
    museum.attributes.interest_score = Some(1);
    museum.attributes.interest_tags = vec!["museum".into()];
    museum.attributes.place_id = Some("pl-museum-main".into());
    let mut program = offer("off-adm-museum-program", Admissions, 19_500, Quote);
    program.title = "Museum family program".into();
    program.attributes.interest_score = Some(2);
    program.attributes.interest_tags = vec!["museum".into(), "family".into()];
    program.attributes.place_id = Some("pl-museum-main".into());

    let mut main = place("pl-museum-main", "Main Museum", "museum", 60);
    main.reservation = Some("required".into());
    main.cost_minor = Some(7_500);
    main.timed_entry = Some("09:30".into());
    main.opening = open_both("09:30", "17:00");
    let mut annex = place("pl-museum-annex", "Museum Annex", "museum", 45);
    annex.step_free = None;
    annex.opening = open_both("10:00", "17:00");
    let mut lunch = place("pl-lunch-veg", "Green Table", "restaurant", 45);
    lunch.dietary = vec!["vegetarian".into()];
    lunch.opening = open_both("11:00", "15:00");
    let mut park = place("pl-park-walk", "Riverside Walk", "outdoor", 60);
    park.setting = Some("outdoor".into());
    let mut plaza = place("pl-rest-plaza", "Quiet Court Plaza", "outdoor", 30);
    plaza.rest_spot = Some(true);
    plaza.opening = open_both("07:00", "20:00");
    let mut hotel = place("pl-hotel-midtown", "Harbor Lantern Hotel", "", 0);
    hotel.kind = Some("lodging".into());

    let route = |id: &str, from: &str, to: &str, mode: &str, minutes: i64| Route {
        id: id.into(),
        from_place: from.into(),
        to_place: to.into(),
        mode: mode.into(),
        minutes,
        step_free: Some(true),
        available: true,
        source_id: Some("src-synthetic-routes".into()),
        ..Default::default()
    };

    Catalog {
        manifest: Some(Manifest {
            id: "nyc-offers/v1".into(),
            clock: Some(CLOCK.into()),
            timezone: Some(ZONE.into()),
            currency: Some("USD".into()),
            ..Default::default()
        }),
        offers: vec![air, std, flex, hold, meals, subway, car, museum, program],
        places: vec![main, annex, lunch, park, plaza, hotel],
        routes: vec![
            Route { buffer_min: Some(15), buffer_note: Some("walk to station and allow for delay".into()), ..route("rt-museum-lunch", "pl-museum-main", "pl-lunch-veg", "subway", 20) },
            Route { buffer_min: Some(0), ..route("rt-lunch-rest", "pl-lunch-veg", "pl-rest-plaza", "walk", 0) },
            route("rt-rest-park", "pl-rest-plaza", "pl-park-walk", "walk", 10),
            route("rt-museum-annex", "pl-museum-main", "pl-museum-annex", "walk", 10),
        ],
        clauses: vec![Clause {
            id: "cl-hotel-flex-cancel".into(),
            offer_id: "off-hotel-flex".into(),
            offer_version: Some(1),
            source_version_id: Some("src-hotel-flex-terms".into()),
            section: "Cancellation · refundable room".into(),
            text: "Cancel before January 15 at 18:00 New York time for a full refund. From 18:00, the one-night charge is retained.".into(),
            kind: "cancellation".into(),
            cutoff_local: Some("2027-01-15T18:00".into()),
            cutoff_zone: Some(ZONE.into()),
            penalty_before_minor: Some(0),
            penalty_after_minor: Some(32_000),
            currency: Some("USD".into()),
            conflict_group: Some("hotel-flex-cancel".into()),
            source_id: Some("src-hotel-flex-terms".into()),
        }],
        sources: ["src-synthetic-offers", "src-synthetic-places", "src-synthetic-routes", "src-hotel-flex-terms"]
            .iter()
            .map(|id| Source {
                id: (*id).into(),
                uri: Some(format!("https://fixtures.example.test/{id}")),
                publisher: Some("Travel Planner fixtures".into()),
                rights: Some("project-authored".into()),
                ..Default::default()
            })
            .collect(),
        ..Default::default()
    }
}

/// Worked catalog plus `off-hotel-flex` version 2 and a USD 20 mandatory resort fee.
pub fn resort_fee_catalog() -> Catalog {
    let mut cat = worked_catalog();
    let mut v2 = cat
        .offers
        .iter()
        .find(|o| o.id == "off-hotel-flex")
        .cloned()
        .expect("flex");
    v2.version = 2;
    v2.checked_at = ts("2026-12-14T09:00:00-05:00");
    cat.offers.push(v2);
    let mut fee = offer(
        "off-fee-resort-flex",
        OfferKind::MandatoryFee,
        2_000,
        PriceLabel::Quote,
    );
    fee.title = "Mandatory resort fee".into();
    fee.parent_offer_id = Some("off-hotel-flex".into());
    fee.checked_at = ts("2026-12-14T09:00:00-05:00");
    fee.attributes
        .extra
        .insert("parent_offer_version".into(), serde_json::json!(2));
    cat.offers.push(fee);
    cat
}
