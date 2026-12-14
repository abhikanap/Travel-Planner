//! The NYC family-weekend worked case (specs/000-interfaces.md §3) expressed as model inputs.
//! Used by the live test and the checked-in replays; the worker should build byte-identical
//! inputs from the catalog for the fixture profile to hit (compare with [`crate::input_hash`]).
use std::time::Duration;

use crate::ModelRequest;
use crate::tasks::{
    CandidateSummary, ClauseRef, EXPLAIN_CLAUSE, ExplainClauseInput, PROPOSE_CANDIDATES,
    PartyConstraints, PartyShape, ProposeCandidatesInput, SCHEMA_VERSION, TripDates,
};

pub const BUDGET_MINOR: i64 = 120_000;
const AIR: (&str, i64) = ("off-air-bos-jfk", 45_000);
const MEALS: (&str, i64) = ("off-meals-family", 15_000);
/// (short name, offer id, total, refundable)
const LODGING: [(&str, &str, i64, Option<bool>); 2] = [
    ("std", "off-hotel-std", 26_000, None),
    ("flex", "off-hotel-flex", 32_000, Some(true)),
];
/// (short name, offer id, total, transfer minutes)
const TRANSFER: [(&str, &str, i64, u32); 2] = [
    ("subway", "off-transfer-subway", 6_000, 90),
    ("car", "off-transfer-car", 9_000, 40),
];
/// (short name, offer id, total, interest score)
const ADMISSION: [(&str, &str, i64, i64); 2] = [
    ("museum", "off-adm-museum", 7_500, 1),
    ("program", "off-adm-museum-program", 19_500, 2),
];

pub fn party() -> PartyConstraints {
    PartyConstraints {
        destination: "nyc".into(),
        dates: TripDates {
            start: "2027-01-16".into(),
            end: "2027-01-17".into(),
        },
        party: PartyShape {
            adults: 2,
            child_age_bands: vec!["6-12".into()],
            rooms: 1,
        },
        budget_minor: BUDGET_MINOR,
        currency: "USD".into(),
        required: vec!["vegetarian_lunch".into()],
        preferred: vec!["museum".into(), "slow_pace".into()],
        interests: vec!["museum".into()],
    }
}

/// The 8 combinations lodging × transfer × admission, air and meals fixed. The one over the
/// 1200.00 cap (flex + car + program = 1205.00) is kept with an empty label pool.
pub fn candidates() -> Vec<CandidateSummary> {
    let mut out = Vec::new();
    for (ln, lid, lt, refundable) in LODGING {
        for (tn, tid, tt, minutes) in TRANSFER {
            for (an, aid, at, score) in ADMISSION {
                let cash = AIR.1 + MEALS.1 + lt + tt + at;
                let mut pool: Vec<String> = Vec::new();
                if cash <= BUDGET_MINOR {
                    pool.push("value".into());
                    pool.push("balanced".into());
                    if refundable == Some(true) {
                        pool.push("flexible_comfort".into());
                    }
                    pool.push("interest_led".into());
                }
                out.push(CandidateSummary {
                    candidate_id: format!("cand-{ln}-{tn}-{an}"),
                    label_pool: pool,
                    cash_total_minor: cash,
                    transfer_minutes: minutes,
                    refundable,
                    interest_score: score,
                    offer_ids: vec![
                        AIR.0.into(),
                        lid.into(),
                        MEALS.0.into(),
                        tid.into(),
                        aid.into(),
                    ],
                });
            }
        }
    }
    out
}

pub fn propose_input() -> ProposeCandidatesInput {
    ProposeCandidatesInput::new(party(), candidates())
}

pub const FLEX_CLAUSE_ID: &str = "cl-hotel-flex-cancel";

pub fn explain_input() -> ExplainClauseInput {
    ExplainClauseInput {
        question: "If we cancel the refundable room now, do we get a full refund?".into(),
        clause: ClauseRef {
            id: FLEX_CLAUSE_ID.into(),
            section: "Cancellation · refundable room".into(),
            text: "Cancel before January 15 at 18:00 New York time for a full refund. From 18:00, \
                   the one-night charge is retained."
                .into(),
        },
        scenario_time_local: "2027-01-15T17:59".into(),
    }
}

pub fn propose_request(timeout: Duration) -> ModelRequest {
    let input = propose_input();
    ModelRequest {
        task: PROPOSE_CANDIDATES.into(),
        schema_version: SCHEMA_VERSION.into(),
        evidence_ids: input.candidate_ids(),
        input: input.to_value(),
        timeout,
    }
}

pub fn explain_request(timeout: Duration) -> ModelRequest {
    ModelRequest {
        task: EXPLAIN_CLAUSE.into(),
        schema_version: SCHEMA_VERSION.into(),
        input: explain_input().to_value(),
        evidence_ids: vec![FLEX_CLAUSE_ID.into()],
        timeout,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn worked_case_totals_match_spec() {
        let c = propose_input().candidates;
        assert_eq!(c.len(), 8);
        let cash = |id: &str| {
            c.iter()
                .find(|x| x.candidate_id == id)
                .unwrap()
                .cash_total_minor
        };
        assert_eq!(cash("cand-std-subway-museum"), 99_500); // value
        assert_eq!(cash("cand-std-car-museum"), 102_500); // balanced
        assert_eq!(cash("cand-flex-subway-museum"), 105_500); // flexible_comfort
        assert_eq!(cash("cand-std-subway-program"), 111_500); // interest_led
        let over = c
            .iter()
            .find(|x| x.candidate_id == "cand-flex-car-program")
            .unwrap();
        assert_eq!(over.cash_total_minor, 120_500);
        assert!(over.label_pool.is_empty());
    }
}
