//! Deterministic policy answers bound to one offer (TP-06).

use serde::{Deserialize, Serialize};

use crate::catalog::{Catalog, Clause, Offer, OfferKind};
use crate::money::format_minor;
use crate::time::{parse_local, to_utc, zone};

/// `POST /runs/{id}/policy-answers` request.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub struct PolicyQuestion {
    #[serde(default)]
    pub offer_id: Option<String>,
    /// Optional pinned offer version; defaults to the latest version in the catalog.
    #[serde(default)]
    pub offer_version: Option<u32>,
    #[serde(default)]
    pub question: String,
    /// `YYYY-MM-DDTHH:MM` in the clause's cutoff zone (the traveler's scenario time).
    #[serde(default)]
    pub scenario_time_local: Option<String>,
    /// Zone of `scenario_time_local`; defaults to the clause's cutoff zone.
    #[serde(default)]
    pub scenario_zone: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PolicyStatus {
    Supported,
    Unknown,
    Conflict,
    NeedsInput,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub struct PolicyAnswer {
    pub status: PolicyStatus,
    pub display: String,
    pub penalty_minor: Option<i64>,
    pub currency: Option<String>,
    pub cutoff_local: Option<String>,
    pub cutoff_zone: Option<String>,
    pub section: Option<String>,
    pub quote: Option<String>,
    pub clause_ids: Vec<String>,
    /// Machine reason: `missing_terms | conflicting_terms | ambiguous_rate | unknown_offer |
    /// no_offer | missing_scenario_time | invalid_scenario_time | unparseable_terms`; `None` when supported.
    pub reason: Option<String>,
    /// For `needs_input`: `scenario_time_local | rate_class | offer_version`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub missing_inputs: Vec<String>,
}

impl PolicyAnswer {
    fn bare(status: PolicyStatus, display: &str, reason: &str) -> Self {
        PolicyAnswer {
            status,
            display: display.into(),
            penalty_minor: None,
            currency: None,
            cutoff_local: None,
            cutoff_zone: None,
            section: None,
            quote: None,
            clause_ids: vec![],
            reason: Some(reason.into()),
            missing_inputs: vec![],
        }
    }
}

fn latest_offer<'a>(cat: &'a Catalog, id: &str, version: Option<u32>) -> Option<&'a Offer> {
    cat.offers
        .iter()
        .filter(|o| o.id == id && version.is_none_or(|v| o.version == v))
        .max_by_key(|o| o.version)
}

/// Cancellation clauses that govern `offer`: clauses bound to this exact version (or to no
/// version); if there are none, the clauses of the most recent earlier version carry forward
/// (a new quote revision such as an added resort fee does not drop the cancellation terms).
fn governing_clauses<'a>(cat: &'a Catalog, offer: &Offer) -> Vec<&'a Clause> {
    let cancel = |c: &&Clause| c.kind.is_empty() || c.kind == "cancellation";
    let exact: Vec<&Clause> = cat
        .clauses_for(&offer.id, Some(offer.version))
        .into_iter()
        .filter(cancel)
        .collect();
    if !exact.is_empty() {
        return exact;
    }
    let prior = cat
        .clauses
        .iter()
        .filter(|c| c.offer_id == offer.id)
        .filter(cancel)
        .filter_map(|c| c.offer_version)
        .filter(|v| *v < offer.version)
        .max();
    match prior {
        Some(v) => cat
            .clauses
            .iter()
            .filter(|c| c.offer_id == offer.id && c.offer_version == Some(v))
            .filter(cancel)
            .collect(),
        None => Vec::new(),
    }
}

fn conflicting(cs: &[&Clause]) -> bool {
    for (i, a) in cs.iter().enumerate() {
        for b in &cs[i + 1..] {
            let same_group = match (&a.conflict_group, &b.conflict_group) {
                (Some(x), Some(y)) => x == y,
                (None, None) => true,
                _ => false,
            };
            let differ = a.penalty_before_minor != b.penalty_before_minor
                || a.penalty_after_minor != b.penalty_after_minor
                || a.cutoff_local != b.cutoff_local;
            if same_group && differ {
                return true;
            }
        }
    }
    false
}

/// The single, non-conflicting, parseable clause for an offer (used by the planner's
/// Flexible/Comfort rule: "refundable with a supported clause").
pub fn supported_clause<'a>(cat: &'a Catalog, offer: &Offer) -> Option<&'a Clause> {
    let cs = governing_clauses(cat, offer);
    if cs.is_empty() || conflicting(&cs) {
        return None;
    }
    cs.into_iter().find(|c| {
        c.cutoff_local.as_deref().and_then(parse_local).is_some()
            && c.penalty_before_minor.is_some()
            && c.penalty_after_minor.is_some()
    })
}

/// Answer a cancellation question deterministically from clauses on file.
pub fn answer_policy(cat: &Catalog, q: &PolicyQuestion) -> PolicyAnswer {
    let offer = match &q.offer_id {
        Some(id) => match latest_offer(cat, id, q.offer_version) {
            Some(o) => o,
            None => return PolicyAnswer::bare(PolicyStatus::Unknown, "Unknown", "unknown_offer"),
        },
        None => {
            let mut ids: Vec<&str> = cat
                .offers
                .iter()
                .filter(|o| o.kind == OfferKind::Lodging)
                .map(|o| o.id.as_str())
                .collect();
            ids.sort();
            ids.dedup();
            match ids.as_slice() {
                [] => return PolicyAnswer::bare(PolicyStatus::Unknown, "Unknown", "no_offer"),
                [one] => latest_offer(cat, one, None).expect("listed offer exists"),
                many => {
                    let mut a = PolicyAnswer::bare(
                        PolicyStatus::NeedsInput,
                        &format!("Which rate applies? Choose one of: {}.", many.join(", ")),
                        "ambiguous_rate",
                    );
                    a.missing_inputs = vec!["rate_class".into()];
                    return a;
                }
            }
        }
    };

    let cs = governing_clauses(cat, offer);
    if cs.is_empty() {
        let mut a = PolicyAnswer::bare(PolicyStatus::Unknown, "Unknown", "missing_terms");
        a.currency = Some(offer.currency.clone());
        return a;
    }
    if conflicting(&cs) {
        let mut a = PolicyAnswer::bare(PolicyStatus::Conflict, "Unknown", "conflicting_terms");
        a.clause_ids = cs.iter().map(|c| c.id.clone()).collect();
        a.currency = Some(offer.currency.clone());
        return a;
    }
    let c = cs[0];
    let czone = c
        .cutoff_zone
        .clone()
        .unwrap_or_else(|| offer.local_zone.clone());
    let mut a = PolicyAnswer {
        status: PolicyStatus::Supported,
        display: String::new(),
        penalty_minor: None,
        currency: Some(c.currency.clone().unwrap_or_else(|| offer.currency.clone())),
        cutoff_local: c.cutoff_local.clone(),
        cutoff_zone: Some(czone.clone()),
        section: Some(c.section.clone()),
        quote: Some(c.text.clone()),
        clause_ids: vec![c.id.clone()],
        reason: None,
        missing_inputs: vec![],
    };
    let (Some(cut), Some(before), Some(after)) = (
        c.cutoff_local.as_deref().and_then(parse_local),
        c.penalty_before_minor,
        c.penalty_after_minor,
    ) else {
        a.status = PolicyStatus::Unknown;
        a.display = "Unknown".into();
        a.reason = Some("unparseable_terms".into());
        return a;
    };
    let Some(raw) = q.scenario_time_local.as_deref() else {
        a.status = PolicyStatus::NeedsInput;
        a.display = format!(
            "When would you cancel? The deadline is {} {}.",
            cut.format("%Y-%m-%d %H:%M"),
            czone
        );
        a.reason = Some("missing_scenario_time".into());
        a.missing_inputs = vec!["scenario_time_local".into()];
        return a;
    };
    let Some(when) = parse_local(raw) else {
        a.status = PolicyStatus::NeedsInput;
        a.display = "Give the cancellation time as YYYY-MM-DDTHH:MM local time.".into();
        a.reason = Some("invalid_scenario_time".into());
        a.missing_inputs = vec!["scenario_time_local".into()];
        return a;
    };
    let tz = zone(&czone);
    let stz = q.scenario_zone.as_deref().map(zone).unwrap_or(tz);
    let penalty = if to_utc(when, stz) < to_utc(cut, tz) {
        before
    } else {
        after
    };
    let cur = a.currency.clone().unwrap_or_default();
    a.penalty_minor = Some(penalty);
    a.display = format!(
        "Cancelling at {} costs {} (deadline {} {}).",
        when.format("%Y-%m-%d %H:%M"),
        format_minor(penalty, &cur),
        cut.format("%Y-%m-%d %H:%M"),
        czone
    );
    a
}
