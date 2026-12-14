//! `propose_candidates` input built exactly like `tp_adapters::worked_case`, so fixture replays
//! hit for the worked case, plus the mapping back from model candidate IDs to planner IDs.

use std::collections::{BTreeMap, HashMap};

use serde_json::Value;
use tp_adapters::{
    CandidateSummary, LABELS, PROPOSE_CANDIDATES, PartyConstraints, ProposeCandidatesInput,
    SCHEMA_VERSION,
};

use crate::planner::{Candidate, OfferInfo};

/// The model-facing candidate set and the ID mapping.
#[derive(Debug, Clone)]
pub struct ProposalInput {
    pub input: ProposeCandidatesInput,
    /// model candidate ID → planner candidate ID
    pub to_planner: HashMap<String, String>,
}

impl ProposalInput {
    pub fn request(&self, timeout: std::time::Duration) -> tp_adapters::ModelRequest {
        tp_adapters::ModelRequest {
            task: PROPOSE_CANDIDATES.into(),
            schema_version: SCHEMA_VERSION.into(),
            evidence_ids: self.input.candidate_ids(),
            input: self.input.to_value(),
            timeout,
        }
    }

    /// Translate a validated `ranking` object into label → planner candidate ID.
    pub fn ranking_for_planner(&self, output: &Value) -> BTreeMap<String, String> {
        let mut out = BTreeMap::new();
        for label in LABELS {
            if let Some(id) = output["ranking"][label].as_str()
                && let Some(pid) = self.to_planner.get(id)
            {
                out.insert(label.to_string(), pid.clone());
            }
        }
        out
    }
}

/// Party constraints from the stored brief (same fields and order as the request).
pub fn party_from_brief(brief: &Value) -> Option<PartyConstraints> {
    let strs = |v: &Value| -> Vec<String> {
        v.as_array()
            .map(|a| {
                a.iter()
                    .filter_map(|x| x.as_str().map(String::from))
                    .collect()
            })
            .unwrap_or_default()
    };
    let dates = &brief["dates"];
    let (start, end) = match (dates["start"].as_str(), dates["end"].as_str()) {
        (Some(s), Some(e)) => (s.to_string(), e.to_string()),
        // flexible window: give the model the window bounds
        _ => (
            dates["earliest"].as_str()?.to_string(),
            dates["latest"].as_str()?.to_string(),
        ),
    };
    serde_json::from_value(serde_json::json!({
        "destination": brief["destination"].as_str()?,
        "dates": {"start": start, "end": end},
        "party": {
            "adults": brief["party"]["adults"].as_u64()?,
            "child_age_bands": strs(&brief["party"]["child_age_bands"]),
            "rooms": brief["party"]["rooms"].as_u64()?,
        },
        "budget_minor": brief["budget"]["minor"].as_i64()?,
        "currency": brief["budget"]["currency"].as_str()?,
        "required": strs(&brief["required"]),
        "preferred": strs(&brief["preferred"]),
        "interests": strs(&brief["interests"]),
    }))
    .ok()
}

/// Build the `propose_candidates` input from the planner's candidates, keeping the planner's
/// candidate IDs (`cand-<12 hex>`, deterministic per catalog + brief) and using
/// [`ProposeCandidatesInput::new`] for canonical ordering, so the input hash is stable and fixture
/// replays recorded from a real run hit. Label pools are the planner's qualifying labels for
/// candidates within the cap, empty otherwise. Holds and fees are not listed as offers.
pub fn build_input(
    party: PartyConstraints,
    candidates: &[Candidate],
    offer: impl Fn(&str) -> Option<OfferInfo>,
) -> ProposalInput {
    let mut summaries = Vec::with_capacity(candidates.len());
    let mut to_planner = HashMap::new();
    for c in candidates {
        let infos: Vec<OfferInfo> = c.offer_ids.iter().filter_map(|id| offer(id)).collect();
        let refundable = infos
            .iter()
            .find(|o| o.kind == "lodging")
            .and_then(|o| o.refundable);
        let label_pool = if c.within_cap {
            LABELS
                .iter()
                .filter(|l| c.qualifies.iter().any(|q| q == *l))
                .map(|l| l.to_string())
                .collect()
        } else {
            Vec::new()
        };
        summaries.push(CandidateSummary {
            candidate_id: c.candidate_id.clone(),
            label_pool,
            cash_total_minor: c.cash_total_minor,
            transfer_minutes: c.transfer_minutes.max(0) as u32,
            refundable,
            interest_score: c.interest_score,
            offer_ids: c
                .offer_ids
                .iter()
                .filter(|id| {
                    offer(id).is_none_or(|o| o.kind != "hold" && o.kind != "mandatory_fee")
                })
                .cloned()
                .collect(),
        });
        to_planner.insert(c.candidate_id.clone(), c.candidate_id.clone());
    }
    ProposalInput {
        input: ProposeCandidatesInput::new(party, summaries),
        to_planner,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn worked_brief() -> Value {
        json!({"destination":"nyc","origin":"BOS","local_only":false,
               "dates":{"start":"2027-01-16","end":"2027-01-17"},
               "party":{"adults":2,"child_age_bands":["6-12"],"rooms":1},
               "budget":{"currency":"USD","minor":120000},
               "required":["vegetarian_lunch"],"preferred":["museum","slow_pace"],"interests":["museum"]})
    }

    #[test]
    fn party_matches_worked_case() {
        assert_eq!(
            party_from_brief(&worked_brief()).unwrap(),
            tp_adapters::worked_case::party()
        );
    }

    #[test]
    fn input_is_order_independent_and_skips_holds() {
        let offer = |id: &str| {
            Some(OfferInfo {
                id: id.into(),
                version: 1,
                kind: match id {
                    "h" => "hold",
                    "l" => "lodging",
                    _ => "transport",
                }
                .into(),
                refundable: (id == "l").then_some(true),
                clause_ids: vec![],
            })
        };
        let a = Candidate {
            candidate_id: "cand-b".into(),
            offer_ids: vec!["t".into(), "l".into(), "h".into()],
            cash_total_minor: 10,
            holds_total_minor: 5,
            transfer_minutes: 3,
            interest_score: 1,
            within_cap: true,
            qualifies: vec!["interest_led".into(), "value".into()],
        };
        let mut b = a.clone();
        b.candidate_id = "cand-a".into();
        b.within_cap = false;
        let party = party_from_brief(&worked_brief()).unwrap();
        let p1 = build_input(party.clone(), &[a.clone(), b.clone()], offer);
        let p2 = build_input(party, &[b, a], offer);
        assert_eq!(p1.input, p2.input);
        let c = &p1.input.candidates;
        assert_eq!(c[0].candidate_id, "cand-a");
        assert!(c[0].label_pool.is_empty());
        assert_eq!(c[1].label_pool, ["value", "interest_led"]);
        assert_eq!(c[1].offer_ids, ["l", "t"]);
        assert_eq!(c[1].refundable, Some(true));
        let r = p1.ranking_for_planner(&json!({"ranking": {"value": "cand-b"}}));
        assert_eq!(r["value"], "cand-b");
    }
}
