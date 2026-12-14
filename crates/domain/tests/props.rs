//! Property tests over randomized worked-case-shaped catalogs.

use proptest::prelude::*;
use tp_domain::catalog::OfferKind;
use tp_domain::testkit::{offer, today, worked_brief, worked_catalog};
use tp_domain::{Catalog, OfferKind as K, PlanOptions, PriceLabel, RowKind, plan, validate_brief};

#[derive(Debug, Clone)]
struct Gen {
    hotels: Vec<(i64, Option<bool>, bool)>, // price, refundable, has hold
    transfers: Vec<(i64, i64)>,             // price, minutes
    admissions: Vec<(i64, i64)>,            // price, interest
    meals: i64,
    air: i64,
    cap: i64,
}

fn catalog_gen() -> impl Strategy<Value = Gen> {
    (
        prop::collection::vec(
            (
                5_000i64..60_000,
                prop::option::of(any::<bool>()),
                any::<bool>(),
            ),
            1..4,
        ),
        prop::collection::vec((1_000i64..15_000, 10i64..150), 1..4),
        prop::collection::vec((0i64..30_000, 0i64..4), 1..4),
        5_000i64..30_000,
        20_000i64..80_000,
        50_000i64..250_000,
    )
        .prop_map(|(hotels, transfers, admissions, meals, air, cap)| Gen {
            hotels,
            transfers,
            admissions,
            meals,
            air,
            cap,
        })
}

fn build(g: &Gen) -> Catalog {
    let mut cat = worked_catalog();
    let base = cat.clone();
    let air = base
        .offers
        .iter()
        .find(|o| o.id == "off-air-bos-jfk")
        .unwrap()
        .clone();
    cat.offers.clear();
    cat.offers.push(tp_domain::Offer {
        party_total_minor: g.air,
        ..air
    });
    let mut m = offer("off-meals", K::Meals, g.meals, PriceLabel::Estimate);
    m.title = "Meals".into();
    cat.offers.push(m);
    for (i, (price, refundable, hold)) in g.hotels.iter().enumerate() {
        let id = format!("off-hotel-{i}");
        let mut h = offer(&id, K::Lodging, *price, PriceLabel::Quote);
        h.attributes.refundable = *refundable;
        cat.offers.push(h);
        if *hold {
            let mut hd = offer(
                &format!("off-hold-{i}"),
                K::Hold,
                10_000,
                PriceLabel::RefundableHold,
            );
            hd.parent_offer_id = Some(id.clone());
            hd.included_in_cash = i % 2 == 0; // even a mislabeled hold must never count in cash
            cat.offers.push(hd);
        }
        if refundable == &Some(true) {
            let mut c = base.clauses[0].clone();
            c.id = format!("cl-{id}");
            c.offer_id = id.clone();
            cat.clauses.push(c);
        }
    }
    cat.clauses.retain(|c| c.offer_id != "off-hotel-flex");
    for (i, (price, minutes)) in g.transfers.iter().enumerate() {
        let mut t = offer(
            &format!("off-transfer-{i}"),
            K::Transfers,
            *price,
            PriceLabel::Quote,
        );
        t.attributes.transfer_minutes = Some(*minutes);
        cat.offers.push(t);
    }
    for (i, (price, interest)) in g.admissions.iter().enumerate() {
        let mut a = offer(
            &format!("off-adm-{i}"),
            K::Admissions,
            *price,
            PriceLabel::Quote,
        );
        a.attributes.interest_score = Some(*interest);
        a.attributes.place_id = Some("pl-museum-main".into());
        cat.offers.push(a);
    }
    cat
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(96))]

    #[test]
    fn invariants_hold(g in catalog_gen()) {
        let cat = build(&g);
        let mut b = worked_brief();
        b.budget.minor = g.cap;
        let trip = validate_brief(&b, today()).unwrap();
        let out = plan(&cat, &trip, &PlanOptions { run_seed: "prop".into(), ..Default::default() });

        // Present + missing labels cover all four exactly once.
        prop_assert_eq!(out.variants.len() + out.missing_labels.len(), 4);

        for v in &out.variants {
            // Totals = sum of included lines; holds = sum of hold lines; holds never in cash.
            let cash: i64 = v.cost_lines.iter().filter(|l| l.included_in_cash).map(|l| l.party_total_minor).sum();
            prop_assert_eq!(cash, v.cash_total_minor);
            let holds: i64 = v.cost_lines.iter().filter(|l| l.line_type == OfferKind::Hold).map(|l| l.party_total_minor).sum();
            prop_assert_eq!(holds, v.holds_total_minor);
            prop_assert!(v.cost_lines.iter().all(|l| l.line_type != OfferKind::Hold || !l.included_in_cash));
            prop_assert!(v.cash_total_minor <= g.cap);

            // No overlapping day rows; durations from instants.
            for day in &v.days {
                for w in day.rows.windows(2) {
                    prop_assert!(w[0].end_utc <= w[1].start_utc, "overlap {} / {}", w[0].title, w[1].title);
                }
                for r in &day.rows {
                    prop_assert_eq!(r.duration_min, (r.end_utc - r.start_utc).num_minutes());
                    prop_assert!(r.duration_min >= 0);
                }
            }
            prop_assert!(v.days.iter().flat_map(|d| d.rows.iter()).any(|r| r.kind == RowKind::Rest));
        }

        // Pairwise distinct on offer IDs + stop IDs.
        for (i, a) in out.variants.iter().enumerate() {
            for b in &out.variants[i + 1..] {
                let mut ao = a.offer_ids.clone(); ao.sort();
                let mut bo = b.offer_ids.clone(); bo.sort();
                let mut as_ = a.stop_ids.clone(); as_.sort();
                let mut bs = b.stop_ids.clone(); bs.sort();
                prop_assert!(ao != bo || as_ != bs);
            }
        }

        // Value is the global minimum among within-cap candidates.
        if let Some(v) = out.variants.iter().find(|v| v.label == tp_domain::Label::Value) {
            let min = out.candidates.iter().filter(|c| c.within_cap).map(|c| c.cash_total_minor).min().unwrap();
            prop_assert_eq!(v.cash_total_minor, min);
        }
    }
}
