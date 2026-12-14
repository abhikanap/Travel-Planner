use chrono::{DateTime, Duration, NaiveDate, NaiveDateTime, Utc};
use tp_domain::testkit::{today, worked_brief, worked_catalog};
use tp_domain::time::{parse_local, to_utc, zone};
use tp_domain::wire::maps_url;
use tp_domain::{DayRow, Label, PlanOptions, RowKind, Variant, plan, validate_brief};

fn ndt(s: &str) -> NaiveDateTime {
    parse_local(s).unwrap()
}

fn variants() -> Vec<Variant> {
    let trip = validate_brief(&worked_brief(), today()).unwrap();
    plan(&worked_catalog(), &trip, &PlanOptions::default()).variants
}

fn ny(s: &str) -> DateTime<Utc> {
    to_utc(ndt(s), zone("America/New_York"))
}

#[test]
fn dst_spring_forward_row_duration_from_instants() {
    let tz = zone("America/New_York");
    // 01:30 → 03:30 local on 2027-03-14 spans the 02:00 gap: 60 real minutes.
    let r = DayRow::from_local(
        ndt("2027-03-14T01:30"),
        ndt("2027-03-14T03:30"),
        tz,
        RowKind::Visit,
        "Across DST",
    );
    assert_eq!(r.duration_min, 60);
    assert_eq!(r.start_utc.to_rfc3339(), "2027-03-14T06:30:00+00:00");
    assert_eq!(r.end_utc.to_rfc3339(), "2027-03-14T07:30:00+00:00");
    // Built from a start + 90 elapsed minutes, the local end skips the gap.
    let r = DayRow::from_start(ny("2027-03-14T01:15"), 90, tz, RowKind::Travel, "Leg");
    assert_eq!(r.start_local, "2027-03-14T01:15");
    assert_eq!(r.end_local, "2027-03-14T03:45");
    assert_eq!(r.duration_min, 90);
    // Fall back: 01:00 → 03:00 local on 2027-11-07 is 180 real minutes (01:xx occurs twice).
    let r = DayRow::from_local(
        ndt("2027-11-07T00:30"),
        ndt("2027-11-07T03:00"),
        tz,
        RowKind::Rest,
        "Across fold",
    );
    assert_eq!(r.duration_min, 210);
    let json = serde_json::to_value(&r).unwrap();
    assert!(json["start_utc"].as_str().unwrap().ends_with('Z'));
}

#[test]
fn day_matches_product_excerpt() {
    let v = &variants()[0];
    let day1 = &v.days[0];
    assert_eq!(day1.date, NaiveDate::from_ymd_opt(2027, 1, 16).unwrap());
    assert_eq!(day1.borough, "Manhattan");
    let sig: Vec<(String, i64, RowKind)> = day1
        .rows
        .iter()
        .filter(|r| {
            r.start_local.as_str() >= "2027-01-16T09:30"
                && r.end_local.as_str() <= "2027-01-16T12:20"
        })
        .map(|r| (r.start_local[11..].to_string(), r.duration_min, r.kind))
        .collect();
    assert_eq!(
        sig,
        vec![
            ("09:30".into(), 60, RowKind::Visit),
            ("10:30".into(), 15, RowKind::Buffer),
            ("10:45".into(), 20, RowKind::Travel),
            ("11:05".into(), 45, RowKind::Meal),
            ("11:50".into(), 30, RowKind::Rest),
        ]
    );
}

#[test]
fn day_one_starts_after_arrival_plus_transfer_and_last_day_respects_departure() {
    for v in variants() {
        let one_way = if v.offer_ids.contains(&"off-transfer-car".to_string()) {
            20
        } else {
            45
        };
        let first_stop = v.days[0]
            .rows
            .iter()
            .find(|r| matches!(r.kind, RowKind::Visit | RowKind::Meal))
            .unwrap();
        assert!(first_stop.start_utc >= ny("2027-01-16T07:30") + Duration::minutes(one_way));
        let limit = ny("2027-01-17T18:00") - Duration::minutes(one_way + 120);
        for day in &v.days {
            for r in day
                .rows
                .iter()
                .filter(|r| matches!(r.kind, RowKind::Visit | RowKind::Meal | RowKind::Rest))
            {
                assert!(
                    r.end_utc <= limit,
                    "{:?} {} ends after {}",
                    v.label,
                    r.title,
                    limit
                );
            }
        }
        let last = v.days.last().unwrap().rows.last().unwrap();
        assert_eq!(last.kind, RowKind::Buffer);
        assert_eq!(last.duration_min, 120);
        assert_eq!(last.end_utc, ny("2027-01-17T18:00"));
    }
}

#[test]
fn buffer_between_consecutive_stops_and_rest_row() {
    for v in variants() {
        let rows: Vec<&DayRow> = v.days.iter().flat_map(|d| d.rows.iter()).collect();
        assert!(
            rows.iter().any(|r| r.kind == RowKind::Rest),
            "{:?} has a rest row",
            v.label
        );
        for day in &v.days {
            let stops: Vec<usize> = day
                .rows
                .iter()
                .enumerate()
                .filter(|(_, r)| matches!(r.kind, RowKind::Visit | RowKind::Meal))
                .map(|(i, _)| i)
                .collect();
            for w in stops.windows(2) {
                let between = &day.rows[w[0] + 1..w[1]];
                assert!(
                    between.iter().any(|r| r.kind == RowKind::Buffer),
                    "{:?}: buffer between stops",
                    v.label
                );
            }
        }
    }
}

#[test]
fn rows_fit_opening_and_timed_entry_and_have_maps_urls() {
    let cat = worked_catalog();
    for v in variants() {
        for day in &v.days {
            for r in &day.rows {
                assert_eq!(r.duration_min, (r.end_utc - r.start_utc).num_minutes());
                if matches!(r.kind, RowKind::Visit | RowKind::Meal) {
                    let p = cat.place(r.ref_id.as_deref().unwrap()).unwrap();
                    assert_eq!(
                        r.maps_url.as_deref(),
                        Some(maps_url(p.maps_query.as_deref().unwrap()).as_str())
                    );
                    assert!(
                        r.maps_url
                            .as_deref()
                            .unwrap()
                            .starts_with("https://www.google.com/maps/search/?api=1&query=")
                    );
                    if let Some(w) = p.opening.iter().find(|w| w.date == day.date) {
                        assert!(
                            r.start_local[11..] >= *w.open && r.end_local[11..] <= *w.close,
                            "{} outside hours",
                            p.id
                        );
                    }
                    if p.id == "pl-museum-main" {
                        assert_eq!(&r.start_local[11..], "09:30");
                    }
                }
            }
        }
    }
}

#[test]
fn missed_timed_entry_makes_combo_infeasible() {
    let mut cat = worked_catalog();
    // Arrival at 09:20 + transfer cannot make the 09:30 entry on day one; day two has no entry slot
    // because the museum is open only on day one in this variation.
    let air = cat
        .offers
        .iter_mut()
        .find(|o| o.id == "off-air-bos-jfk")
        .unwrap();
    air.attributes.depart_local = Some("2027-01-16T08:00".into());
    air.attributes.arrive_local = Some("2027-01-16T09:20".into());
    let museum = cat
        .places
        .iter_mut()
        .find(|p| p.id == "pl-museum-main")
        .unwrap();
    museum
        .opening
        .retain(|w| w.date.to_string() == "2027-01-16");
    let trip = validate_brief(&worked_brief(), today()).unwrap();
    let out = plan(&cat, &trip, &PlanOptions::default());
    assert!(out.variants.is_empty());
    assert!(
        out.warnings
            .iter()
            .any(|w| w.code == "unschedulable_combinations")
    );
}

#[test]
fn flexible_variant_has_same_schedule_shape() {
    let vs = variants();
    let flex = vs
        .iter()
        .find(|v| v.label == Label::FlexibleComfort)
        .unwrap();
    assert!(flex.stop_ids.contains(&"pl-museum-main".to_string()));
    assert!(flex.stop_ids.contains(&"pl-lunch-veg".to_string()));
}
