//! Evening timed entries (W04e1, `schedule::evening`): a timed stop may run past the default
//! 20:00 day end when it and the return to lodging end by 23:00; untimed stops, the last day
//! and the worked weekend keep their old windows.

use std::path::{Path, PathBuf};

use chrono::NaiveDate;
use tp_domain::schedule::evening::EVENING_HARD_END;
use tp_domain::testkit::{clock_utc, today, worked_brief, worked_catalog};
use tp_domain::{
    Catalog, Label, MissingReason, NormalizedTrip, OpeningWindow, PlanOptions, PlanOutcome,
    RowKind, Variant, plan, validate_brief,
};

const SHOW: &str = "pl-mn-show";
const DAY1: &str = "2027-04-17";

fn fixture_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/nyc/v1")
}

fn catalog() -> Catalog {
    Catalog::load(&fixture_dir()).expect("fixtures/nyc/v1 loads")
}

/// Every case brief in every scenario file, by case ID.
fn scenario_cases() -> Vec<(String, serde_json::Value)> {
    let mut files: Vec<PathBuf> = std::fs::read_dir(fixture_dir().join("scenarios"))
        .unwrap()
        .map(|e| e.unwrap().path())
        .collect();
    files.sort();
    let mut out = Vec::new();
    for f in files {
        let v: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(&f).unwrap()).unwrap();
        for c in v["cases"].as_array().unwrap() {
            out.push((
                c["case_id"].as_str().unwrap().to_string(),
                c["brief"].clone(),
            ));
        }
    }
    out
}

fn theater_trip() -> NormalizedTrip {
    let (_, brief) = scenario_cases()
        .into_iter()
        .find(|(id, _)| id == "gold-mn-theater")
        .expect("case gold-mn-theater");
    validate_brief(&serde_json::from_value(brief).unwrap(), today()).expect("valid brief")
}

fn run(cat: &Catalog, trip: &NormalizedTrip) -> PlanOutcome {
    plan(
        cat,
        trip,
        &PlanOptions {
            now: Some(clock_utc()),
            ..Default::default()
        },
    )
}

/// The theater's timed entry moved to `date` at `hm` (opening = entry .. entry + 150 min).
fn show_at(date: &str, hm: (u32, u32)) -> Catalog {
    let mut cat = catalog();
    let p = cat.places.iter_mut().find(|p| p.id == SHOW).unwrap();
    let start = hm.0 * 60 + hm.1;
    let end = start + 150;
    let f = |m: u32| format!("{:02}:{:02}", m / 60, m % 60);
    p.timed_entry = Some(f(start));
    p.last_entry = Some(f(start));
    p.opening = vec![OpeningWindow {
        date: NaiveDate::parse_from_str(date, "%Y-%m-%d").unwrap(),
        open: f(start),
        close: f(end),
    }];
    // The show's ticket carries a dated session (W04e2), which wins over the place's timed
    // entry: move it with the show.
    set_show_session(&mut cat, Some(format!("{date}T{}", f(start))));
    cat
}

/// Set (or remove, with `None`) the dated `session_local` on the show's admission offers.
fn set_show_session(cat: &mut Catalog, session: Option<String>) {
    for o in cat
        .offers
        .iter_mut()
        .filter(|o| o.attributes.place_id.as_deref() == Some(SHOW))
    {
        match &session {
            Some(s) => {
                o.attributes
                    .extra
                    .insert("session_local".into(), serde_json::Value::String(s.clone()));
            }
            None => {
                o.attributes.extra.remove("session_local");
            }
        }
    }
}

/// (start HH:MM, end HH:MM, kind, ref_id, minutes) for one day of a variant.
fn rows(v: &Variant, date: &str) -> Vec<(String, String, RowKind, Option<String>, i64)> {
    let d = v
        .days
        .iter()
        .find(|d| d.date.to_string() == date)
        .unwrap_or_else(|| panic!("no day {date}"));
    d.rows
        .iter()
        .map(|r| {
            (
                r.start_local[11..].to_string(),
                r.end_local[11..].to_string(),
                r.kind,
                r.ref_id.clone(),
                r.duration_min,
            )
        })
        .collect()
}

fn reasons(out: &PlanOutcome) -> String {
    out.warnings
        .iter()
        .map(|w| w.message.as_str())
        .collect::<Vec<_>>()
        .join(" | ")
}

#[test]
fn gold_mn_theater_schedules_the_evening_show_and_the_walk_back() {
    let cat = catalog();
    let out = run(&cat, &theater_trip());
    let totals: Vec<(Label, i64)> = out
        .variants
        .iter()
        .map(|v| (v.label, v.cash_total_minor))
        .collect();
    assert_eq!(
        totals,
        vec![(Label::Value, 119_700), (Label::Balanced, 123_700)],
        "warnings: {}",
        reasons(&out)
    );
    let value = &out.variants[0];
    assert_eq!(
        value.offer_ids,
        vec![
            "off-mnth-air",
            "off-mnth-hotel",
            "off-mnth-meals",
            "off-mnth-transfer-subway",
            "off-mnth-adm-show"
        ]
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
    assert!(out.warnings.is_empty(), "{}", reasons(&out));
    for v in &out.variants {
        let day = rows(v, DAY1);
        let n = day.len();
        // The curtain is a timed entry: 19:00-21:30 (150 min) ...
        assert_eq!(
            day[n - 3],
            (
                "19:00".into(),
                "21:30".into(),
                RowKind::Visit,
                Some(SHOW.into()),
                150
            )
        );
        // ... then the return to the hotel: 15-min buffer and the 12-min walk, by 23:00.
        assert_eq!(
            day[n - 2],
            ("21:30".into(), "21:45".into(), RowKind::Buffer, None, 15)
        );
        assert_eq!(
            day[n - 1],
            (
                "21:45".into(),
                "21:57".into(),
                RowKind::Travel,
                Some("rt-hotel-show-walk".into()),
                12
            )
        );
        let last = v.days[0].rows.last().unwrap();
        assert!(
            last.title.contains("Harbor Lantern Hotel"),
            "{}",
            last.title
        );
    }
}

#[test]
fn hard_limit_boundary_is_inclusive_and_a_later_show_stays_infeasible() {
    let trip = theater_trip();
    // 20:30 entry ends 23:00; + 27-min walk back = 23:27 > 23:00.
    let out = run(&show_at(DAY1, (20, 30)), &trip);
    assert!(out.variants.is_empty(), "expected infeasible");
    assert_eq!(out.missing_labels.len(), 4);
    assert!(
        out.missing_labels
            .iter()
            .all(|m| m.reason_code == MissingReason::Infeasible)
    );
    let msg = reasons(&out);
    let limit = format!(
        "{:02}:{:02} evening limit",
        EVENING_HARD_END.0, EVENING_HARD_END.1
    );
    for part in [
        "the 20:30 timed entry on 2027-04-17 ends at 23:00, past the day end 20:00",
        "with the 27-min return to lodging the day would end at 23:27",
        limit.as_str(),
    ] {
        assert!(msg.contains(part), "missing {part:?} in {msg}");
    }
    // 20:03 entry ends 22:33; walk back ends exactly 23:00: allowed.
    let out = run(&show_at(DAY1, (20, 3)), &trip);
    let v = out
        .variants
        .first()
        .unwrap_or_else(|| panic!("expected feasible: {}", reasons(&out)));
    let day = rows(v, DAY1);
    assert_eq!(day.last().unwrap().1, "23:00");
    // 20:04 entry: walk back would end 23:01.
    let out = run(&show_at(DAY1, (20, 4)), &trip);
    assert!(out.variants.is_empty(), "23:01 must be infeasible");
}

#[test]
fn a_timed_show_on_the_departure_day_keeps_the_departure_window() {
    // The last day ends at the airport transfer; no evening extension, clear reason.
    let out = run(&show_at("2027-04-18", (19, 0)), &theater_trip());
    assert!(out.variants.is_empty());
    let msg = reasons(&out);
    assert!(msg.contains("it is the trip's last day"), "{msg}");
}

#[test]
fn untimed_stops_still_end_by_twenty_hundred() {
    // Same show without a timed entry: an untimed 19:00-21:30 window cannot pass 20:00.
    let mut cat = catalog();
    let p = cat.places.iter_mut().find(|p| p.id == SHOW).unwrap();
    p.timed_entry = None;
    p.last_entry = None;
    set_show_session(&mut cat, None);
    let out = run(&cat, &theater_trip());
    assert!(
        out.variants.is_empty(),
        "untimed show must not run past 20:00"
    );
    assert!(
        reasons(&out).contains("cannot be visited within its opening or timed-entry window"),
        "{}",
        reasons(&out)
    );

    // Across every scenario case: any row ending after 20:00 is an evening timed stop or the
    // return from one (a buffer or travel row right after a timed visit).
    let cat = catalog();
    for (id, brief) in scenario_cases() {
        let Ok(brief) = serde_json::from_value(brief) else {
            continue;
        };
        let Ok(trip) = validate_brief(&brief, today()) else {
            continue;
        };
        for v in run(&cat, &trip).variants {
            for d in &v.days {
                let mut after_timed = false;
                for r in &d.rows {
                    let timed = r
                        .ref_id
                        .as_deref()
                        .and_then(|x| cat.place(x))
                        .is_some_and(|p| r.kind == RowKind::Visit && p.timed_entry.is_some());
                    if r.end_local[11..] > *"20:00" {
                        assert!(
                            timed || (after_timed && r.kind != RowKind::Visit),
                            "{id} {}: row ends {} ({:?} {})",
                            d.date,
                            r.end_local,
                            r.kind,
                            r.title
                        );
                        assert!(r.end_local[11..] <= *"23:00", "{id}: {}", r.end_local);
                    }
                    after_timed |= timed;
                }
            }
        }
    }
}

#[test]
fn worked_weekend_is_unchanged() {
    let trip = validate_brief(&worked_brief(), today()).unwrap();
    let out = run(&worked_catalog(), &trip);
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
    for v in &out.variants {
        for d in &v.days {
            for r in &d.rows {
                assert!(
                    r.end_local[11..] <= *"20:00",
                    "{}: {}",
                    r.title,
                    r.end_local
                );
            }
        }
    }
}
