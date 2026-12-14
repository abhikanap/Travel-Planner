//! Candidate enumeration and the deterministic label rule (000 §3, TP-02, TP-05).

use std::collections::{BTreeMap, BTreeSet, HashMap};

use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::blocking::Blocking;
use crate::brief::NormalizedTrip;
use crate::catalog::{Catalog, Offer, OfferKind, Place};
use crate::money::format_minor;
use crate::schedule::{ScheduleInput, ScheduledPlan, build_schedule};
use crate::wire::{
    CostLine, Exclusion, Label, MissingLabel, MissingReason, Tradeoff, Variant, Warning,
};

/// Default bound on enumerated combinations (search cap, recorded as a warning when hit).
pub const DEFAULT_MAX_CANDIDATES: usize = 50_000;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub struct PlanOptions {
    /// Seed for deterministic variant IDs (e.g. the run ID).
    pub run_seed: String,
    /// Validated model proposal: label → candidate_id. Applied only if that candidate is
    /// eligible, under cap and distinct for the label; otherwise ignored and noted.
    #[serde(default)]
    pub model_ranking: Option<HashMap<Label, String>>,
    /// Frozen clock: offers checked after it are ignored, offers expired at it are excluded.
    #[serde(default)]
    pub now: Option<DateTime<Utc>>,
    /// Pin offer versions (offer id → version); otherwise the latest version is used.
    #[serde(default)]
    pub offer_versions: Option<HashMap<String, u32>>,
    #[serde(default = "default_max")]
    pub max_candidates: usize,
}

fn default_max() -> usize {
    DEFAULT_MAX_CANDIDATES
}

impl Default for PlanOptions {
    fn default() -> Self {
        PlanOptions {
            run_seed: String::new(),
            model_ranking: None,
            now: None,
            offer_versions: None,
            max_candidates: DEFAULT_MAX_CANDIDATES,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub struct StageCount {
    /// `research | eligibility | scheduling | validation`.
    pub stage: String,
    pub candidates: u64,
    pub accepted: u64,
    pub excluded: u64,
}

/// One feasible combination, as shown to a model for `propose_candidates`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub struct CandidateSummary {
    pub candidate_id: String,
    pub start: NaiveDate,
    pub offer_ids: Vec<String>,
    pub stop_ids: Vec<String>,
    pub cash_total_minor: i64,
    pub holds_total_minor: i64,
    pub transfer_minutes: i64,
    pub interest_score: i64,
    pub within_cap: bool,
    /// Labels whose minimum qualifying rule this candidate meets.
    pub qualifies: Vec<Label>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub struct ModelRankingNote {
    pub label: Label,
    pub candidate_id: String,
    pub accepted: bool,
    pub reason: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub struct PlanOutcome {
    pub variants: Vec<Variant>,
    pub missing_labels: Vec<MissingLabel>,
    /// Items removed because a required condition is unknown or unmet.
    pub exclusions: Vec<Exclusion>,
    pub stage_counts: Vec<StageCount>,
    pub warnings: Vec<Warning>,
    pub candidates: Vec<CandidateSummary>,
    pub model_notes: Vec<ModelRankingNote>,
    pub searched_starts: Vec<NaiveDate>,
    /// Structured blocking reasons when no combination is feasible (W04b), e.g.
    /// `accessible_leg_unavailable` with `[route_id, place_id]`. Also surfaced as warnings.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub blocking: Vec<Blocking>,
}

/// Internal combination record.
#[derive(Debug, Clone)]
struct Combo<'a> {
    id: String,
    start: NaiveDate,
    picks: Vec<&'a Offer>,
    attached: Vec<&'a Offer>,
    cash: i64,
    holds: i64,
    transfer_minutes: i64,
    interest: i64,
    stalest: DateTime<Utc>,
    sorted_ids: Vec<String>,
    schedule: ScheduledPlan,
    flexible_ok: bool,
}

impl Combo<'_> {
    fn distinct_key(&self) -> (Vec<String>, Vec<String>) {
        let mut stops = self.schedule.stop_ids.clone();
        stops.sort();
        stops.dedup();
        (self.sorted_ids.clone(), stops)
    }
    fn lodging(&self) -> Option<&Offer> {
        self.picks
            .iter()
            .copied()
            .find(|o| o.kind == OfferKind::Lodging)
    }
}

/// Hex SHA-256 of `parts` joined by `\x1f`.
fn digest(parts: &[&str]) -> String {
    let mut h = Sha256::new();
    for (i, p) in parts.iter().enumerate() {
        if i > 0 {
            h.update([0x1f]);
        }
        h.update(p.as_bytes());
    }
    hex::encode(h.finalize())
}

/// Deterministic UUID-shaped ID (version nibble 8, RFC 4122 variant) from a hash.
fn uuid_from(parts: &[&str]) -> String {
    let d = digest(parts);
    let b = d.as_bytes();
    let s = |r: std::ops::Range<usize>| std::str::from_utf8(&b[r]).expect("ascii hex").to_string();
    let variant_nibble = match b[16] {
        b'0'..=b'3' => '8',
        b'4'..=b'7' => '9',
        b'8' | b'9' | b'a' | b'b' => 'a',
        _ => 'b',
    };
    format!(
        "{}-{}-8{}-{}{}-{}",
        s(0..8),
        s(8..12),
        s(13..16),
        variant_nibble,
        s(17..20),
        s(20..32)
    )
}

fn candidate_id(start: NaiveDate, sorted_ids: &[String]) -> String {
    let start_s = start.to_string();
    let mut parts: Vec<&str> = vec![start_s.as_str()];
    parts.extend(sorted_ids.iter().map(String::as_str));
    format!("cand-{}", &digest(&parts)[..12])
}

/// Required-condition check for a place. `Some((reason, reason_code))` = exclude.
///
/// A condition that is known false (`step_free: false`, a menu on file without a vegetarian
/// option) gives `required_condition_unmet`; the reason names the condition and its value.
/// Unknown evidence (`null`, no menu on file) gives `required_evidence_missing`, which wins
/// when both occur on the same place.
fn place_exclusion(p: &Place, trip: &NormalizedTrip) -> Option<(String, &'static str)> {
    let mut reasons = Vec::new();
    let mut unknown = false;
    if trip.requires("step_free") {
        match p.step_free {
            Some(true) => {}
            Some(false) => reasons.push("No step-free entry (step_free: false)".to_string()),
            None => {
                unknown = true;
                reasons.push("Step-free entry unverified".to_string())
            }
        }
    }
    if trip.requires("pet_friendly") {
        match p.pet_friendly {
            Some(true) => {}
            Some(false) => reasons.push("Pets not allowed (pet_friendly: false)".to_string()),
            None => {
                unknown = true;
                reasons.push("Pet access unverified".to_string())
            }
        }
    }
    let veg_needed = trip.requires("vegetarian_lunch") || trip.requires("vegetarian_dinner");
    if veg_needed && p.category == "restaurant" {
        if p.dietary.is_empty() {
            unknown = true;
            reasons.push("Vegetarian options unverified".to_string());
        } else if !p
            .dietary
            .iter()
            .any(|d| d.eq_ignore_ascii_case("vegetarian") || d.eq_ignore_ascii_case("vegan"))
        {
            reasons.push(format!(
                "No vegetarian option (dietary on file: {})",
                p.dietary.join(", ")
            ));
        }
    }
    if reasons.is_empty() {
        None
    } else {
        Some((
            reasons.join("; "),
            if unknown {
                "required_evidence_missing"
            } else {
                "required_condition_unmet"
            },
        ))
    }
}

const KNOWN_CONDITIONS: &[&str] = &[
    "step_free",
    "pet_friendly",
    "vegetarian_lunch",
    "vegetarian_dinner",
    "refundable",
    "slow_pace",
    "museum",
];

/// Search membership (000 §3 additions): `dates` must equal the trip's dates exactly.
fn offer_dates_match(o: &Offer, start: NaiveDate, end: NaiveDate) -> bool {
    o.dates
        .as_ref()
        .is_none_or(|ds| ds.start == start && ds.end == end)
}

/// Search membership: `party` must equal the brief's party exactly.
fn offer_party_match(o: &Offer, trip: &NormalizedTrip) -> bool {
    o.party.as_ref().is_none_or(|pp| {
        pp.adults == trip.party.adults
            && pp.children == trip.party.children
            && pp.rooms == trip.party.rooms
    })
}

/// A place is worth reporting/scheduling if it is open on a trip day (or has no hours data).
fn place_relevant(p: &Place, trip: &NormalizedTrip) -> bool {
    if !p.is_poi() {
        return false;
    }
    if p.opening.is_empty() {
        return true;
    }
    trip.candidate_starts.iter().any(|s| {
        let e = trip.end_for(*s);
        p.opening.iter().any(|w| w.date >= *s && w.date <= e)
    })
}

/// Why a required kind had no eligible offer for one start (W04e3).
enum PoolGap {
    /// Every candidate was ruled out by a condition known to be false. The block names the
    /// items (place IDs, else offer IDs) and the unmet conditions.
    KnownUnmet(Blocking),
    /// At least one candidate was ruled out because required evidence is unknown.
    EvidenceMissing,
    /// No candidates, or ruled out for other reasons (currency, occupancy, expiry).
    Other,
}

fn pool_gap(
    cat: &Catalog,
    members: &[&Offer],
    exclusions: &BTreeMap<String, (String, &'static str)>,
    kind: OfferKind,
    start: NaiveDate,
    end: NaiveDate,
) -> PoolGap {
    let cands: Vec<&Offer> = members
        .iter()
        .copied()
        .filter(|o| o.kind == kind && offer_dates_match(o, start, end))
        .collect();
    let codes: Vec<Option<&'static str>> = cands
        .iter()
        .map(|o| exclusions.get(&o.id).map(|(_, c)| *c))
        .collect();
    if codes.contains(&Some("required_evidence_missing")) {
        return PoolGap::EvidenceMissing;
    }
    if cands.is_empty() || codes.iter().any(|c| *c != Some("required_condition_unmet")) {
        return PoolGap::Other;
    }
    let mut ref_ids = Vec::new();
    let mut parts = Vec::new();
    for o in &cands {
        let place = o.attributes.place_id.as_deref().and_then(|p| cat.place(p));
        let rid = place.map_or_else(|| o.id.clone(), |p| p.id.clone());
        if !ref_ids.contains(&rid) {
            ref_ids.push(rid);
        }
        let why = exclusions.get(&o.id).map_or("", |(r, _)| r.as_str());
        let at = place
            .map(|p| format!(" at {} ({})", p.name, p.id))
            .unwrap_or_default();
        parts.push(format!("{}{at}: {why}", o.id));
    }
    let lead = if cands.len() == 1 {
        format!("The only {} offer", kind.as_str())
    } else {
        format!("All {} {} offers", cands.len(), kind.as_str())
    };
    PoolGap::KnownUnmet(Blocking {
        reason_code: "required_condition_unmet".into(),
        ref_ids,
        message: format!(
            "{lead} fails a required condition known to be false, not missing evidence ({}); \
             nothing else is offered on {start}",
            parts.join("; ")
        ),
    })
}

/// Plan up to four labeled variants for a normalized trip.
pub fn plan(cat: &Catalog, trip: &NormalizedTrip, opts: &PlanOptions) -> PlanOutcome {
    let mut out = PlanOutcome {
        searched_starts: trip.candidate_starts.clone(),
        ..Default::default()
    };
    if trip.starts_truncated {
        out.warnings.push(Warning::new(
            "search_window_truncated",
            format!(
                "Flexible window searched only the first {} start dates.",
                trip.candidate_starts.len()
            ),
        ));
    }
    for cond in &trip.required {
        if !KNOWN_CONDITIONS.contains(&cond.as_str()) {
            out.warnings.push(Warning::new(
                "unchecked_condition",
                format!("Required condition '{cond}' has no evidence rule; not checked."),
            ));
        }
    }

    // --- Eligibility of places (required conditions with unknown evidence → excluded). ---
    let mut excluded_places: BTreeSet<String> = BTreeSet::new();
    let mut exclusions: BTreeMap<String, (String, &'static str)> = BTreeMap::new();
    for p in &cat.places {
        if let Some(r) = place_exclusion(p, trip) {
            excluded_places.insert(p.id.clone());
            if place_relevant(p, trip) {
                exclusions.insert(p.id.clone(), r);
            }
        }
    }

    // --- Research: search membership (exact dates + party), then currency, occupancy, expiry. ---
    let current = cat.current_offers(opts.now, opts.offer_versions.as_ref());
    let members: Vec<&Offer> = current
        .iter()
        .copied()
        .filter(|o| offer_party_match(o, trip))
        .filter(|o| {
            trip.candidate_starts
                .iter()
                .any(|s| offer_dates_match(o, *s, trip.end_for(*s)))
        })
        .collect();
    let mut eligible: Vec<&Offer> = Vec::new();
    let mut research_excluded = 0u64;
    for o in &members {
        let reason: Option<(String, &'static str)> = if o.currency != trip.currency {
            Some((
                format!("Priced in {}, not {}", o.currency, trip.currency),
                "currency_mismatch",
            ))
        } else if o.kind == OfferKind::Lodging
            && o.attributes
                .max_occupancy
                .is_some_and(|m| m < trip.party.size)
        {
            Some((
                format!(
                    "Room holds {} of {} travelers",
                    o.attributes.max_occupancy.unwrap_or(0),
                    trip.party.size
                ),
                "over_occupancy",
            ))
        } else {
            match (opts.now, o.expires_at) {
                (Some(now), Some(exp)) if exp <= now => {
                    Some(("Quote expired".to_string(), "quote_expired"))
                }
                _ => None,
            }
        };
        let reason = reason.or_else(|| {
            o.attributes
                .place_id
                .as_ref()
                .filter(|pid| excluded_places.contains(*pid))
                .and_then(|pid| cat.place(pid).and_then(|p| place_exclusion(p, trip)))
        });
        match reason {
            Some(r) => {
                research_excluded += 1;
                exclusions.insert(o.id.clone(), r);
            }
            None => eligible.push(o),
        }
    }
    out.stage_counts.push(StageCount {
        stage: "research".into(),
        candidates: members.len() as u64,
        accepted: eligible.len() as u64,
        excluded: research_excluded,
    });
    out.exclusions = exclusions
        .iter()
        .map(|(k, (r, c))| Exclusion {
            item_id: k.clone(),
            reason: r.clone(),
            reason_code: Some((*c).to_string()),
        })
        .collect();

    // Children (fees/holds) by parent id.
    let mut children: BTreeMap<&str, Vec<&Offer>> = BTreeMap::new();
    for o in &eligible {
        if matches!(o.kind, OfferKind::Hold | OfferKind::MandatoryFee)
            && let Some(pid) = &o.parent_offer_id
        {
            let parent_version = o
                .attributes
                .extra
                .get("parent_offer_version")
                .and_then(|v| v.as_u64());
            let parent_ok = current.iter().any(|p| {
                &p.id == pid && parent_version.is_none_or(|pv| u64::from(p.version) == pv)
            });
            if parent_ok {
                children.entry(pid.as_str()).or_default().push(o);
            }
        }
    }

    // --- Enumerate combinations per candidate start. ---
    let mut combos: Vec<Combo> = Vec::new();
    let mut combos_considered = 0u64;
    let mut schedule_failures: BTreeMap<String, u64> = BTreeMap::new();
    let mut infeasible_kind: Option<String> = None;
    // One entry per start whose required pool came up empty (W04e3).
    let mut pool_gaps: Vec<PoolGap> = Vec::new();
    let mut capped = false;
    'starts: for &start in &trip.candidate_starts {
        let end = trip.end_for(start);
        let mut pools: Vec<Vec<&Offer>> = Vec::new();
        for kind in OfferKind::ENUMERATED {
            let in_catalog = members.iter().any(|o| o.kind == kind);
            let required = match kind {
                OfferKind::Transport => !trip.local_only,
                OfferKind::Lodging => trip.nights > 0 && trip.party.rooms > 0,
                _ => in_catalog,
            };
            if kind == OfferKind::Transport && trip.local_only {
                continue;
            }
            if kind == OfferKind::Lodging && (trip.nights == 0 || trip.party.rooms == 0) {
                continue;
            }
            let mut pool: Vec<&Offer> = eligible
                .iter()
                .copied()
                .filter(|o| o.kind == kind && offer_dates_match(o, start, end))
                .collect();
            pool.sort_by(|a, b| a.id.cmp(&b.id));
            if pool.is_empty() {
                if required {
                    infeasible_kind.get_or_insert_with(|| {
                        format!("No eligible {} offer for {start}", kind.as_str())
                    });
                    pool_gaps.push(pool_gap(cat, &members, &exclusions, kind, start, end));
                    continue 'starts;
                }
                continue;
            }
            pools.push(pool);
        }
        // Cartesian product.
        let mut idx = vec![0usize; pools.len()];
        loop {
            if combos_considered as usize >= opts.max_candidates {
                capped = true;
                break 'starts;
            }
            combos_considered += 1;
            let picks: Vec<&Offer> = idx.iter().enumerate().map(|(k, &i)| pools[k][i]).collect();
            let get = |k: OfferKind| picks.iter().copied().find(|o| o.kind == k);
            let input = ScheduleInput {
                start: Some(start),
                transport: get(OfferKind::Transport),
                transfer: get(OfferKind::Transfers),
                admission: get(OfferKind::Admissions),
                lodging: get(OfferKind::Lodging),
            };
            match build_schedule(cat, trip, &input, &excluded_places) {
                Ok(schedule) => combos.push(make_combo(cat, start, picks, &children, schedule)),
                Err(reason) => *schedule_failures.entry(reason).or_default() += 1,
            }
            // advance (odometer)
            let mut k = pools.len();
            let mut done = true;
            while k > 0 {
                k -= 1;
                idx[k] += 1;
                if idx[k] < pools[k].len() {
                    done = false;
                    break;
                }
                idx[k] = 0;
            }
            if done {
                break;
            }
        }
    }
    if capped {
        out.warnings.push(Warning::new(
            "search_cap_reached",
            format!(
                "Search cap of {} combinations reached; results cover the first combinations only.",
                opts.max_candidates
            ),
        ));
    }
    let items_checked = (cat.places.len() + members.len()) as u64;
    out.stage_counts.push(StageCount {
        stage: "eligibility".into(),
        candidates: items_checked,
        accepted: items_checked - out.exclusions.len() as u64,
        excluded: out.exclusions.len() as u64,
    });
    let sched_excluded: u64 = schedule_failures.values().sum();
    out.stage_counts.push(StageCount {
        stage: "scheduling".into(),
        candidates: combos_considered,
        accepted: combos.len() as u64,
        excluded: sched_excluded,
    });
    for (reason, n) in &schedule_failures {
        out.warnings.push(Warning::new(
            "unschedulable_combinations",
            format!("{n} combination(s) unschedulable: {reason}"),
        ));
    }
    // Structured blocks (`departure_buffer_missed` W04a, `accessible_leg_unavailable` W04b)
    // surface once each under their own code: `item_id` is the first cause, the message lists
    // every ref ID. They become `blocking` only when no combination is feasible.
    let mut structured: Vec<Blocking> = Vec::new();
    for b in schedule_failures.keys().filter_map(|r| Blocking::decode(r)) {
        if !structured.contains(&b) {
            let mut w = Warning::new(
                &b.reason_code,
                format!("{} (refs: {})", b.message, b.ref_ids.join(", ")),
            );
            w.item_id = b.ref_ids.first().cloned();
            out.warnings.push(w);
            structured.push(b);
        }
    }
    if combos.is_empty() {
        out.blocking = structured;
    }
    // Known unmet vs missing evidence (W04e3): when every searched start failed because a
    // required kind had no eligible offer, and every candidate of that kind was ruled out by
    // a condition known to be false, the cause is `required_condition_unmet` → `infeasible`,
    // whatever unknown evidence unrelated items have. If any such candidate was ruled out by
    // missing evidence instead, the gap is `insufficient_evidence`.
    let mut pool_evidence_gap = false;
    if combos.is_empty() && schedule_failures.is_empty() && !pool_gaps.is_empty() {
        pool_evidence_gap = pool_gaps
            .iter()
            .any(|g| matches!(g, PoolGap::EvidenceMissing));
        if pool_gaps
            .iter()
            .all(|g| matches!(g, PoolGap::KnownUnmet(_)))
        {
            let mut ref_ids: Vec<String> = Vec::new();
            for g in &pool_gaps {
                if let PoolGap::KnownUnmet(b) = g {
                    for r in &b.ref_ids {
                        if !ref_ids.contains(r) {
                            ref_ids.push(r.clone());
                        }
                    }
                }
            }
            if let Some(PoolGap::KnownUnmet(first)) = pool_gaps.first() {
                let b = Blocking {
                    reason_code: "required_condition_unmet".into(),
                    ref_ids,
                    message: first.message.clone(),
                };
                let mut w = Warning::new(
                    &b.reason_code,
                    format!("{} (refs: {})", b.message, b.ref_ids.join(", ")),
                );
                w.item_id = b.ref_ids.first().cloned();
                out.warnings.push(w);
                infeasible_kind = Some(b.message.clone());
                out.blocking.push(b);
            }
        }
    }

    // Stable base order: cash asc, fresher first, then offer IDs.
    combos.sort_by(|a, b| {
        a.cash
            .cmp(&b.cash)
            .then(b.stalest.cmp(&a.stalest))
            .then(a.sorted_ids.cmp(&b.sorted_ids))
    });

    let cap = trip.budget_minor;
    out.candidates = combos
        .iter()
        .map(|c| CandidateSummary {
            candidate_id: c.id.clone(),
            start: c.start,
            offer_ids: c.picks.iter().map(|o| o.id.clone()).collect(),
            stop_ids: c.schedule.stop_ids.clone(),
            cash_total_minor: c.cash,
            holds_total_minor: c.holds,
            transfer_minutes: c.transfer_minutes,
            interest_score: c.interest,
            within_cap: c.cash <= cap,
            qualifies: Label::ALL
                .into_iter()
                .filter(|l| qualifies(*l, c))
                .collect(),
        })
        .collect();

    // A structured blocking reason (W04b) is the cause, not an unrelated evidence gap.
    let evidence_gap = pool_evidence_gap
        || (out.blocking.is_empty()
            && out
                .exclusions
                .iter()
                .any(|e| e.reason_code.as_deref() == Some("required_evidence_missing")));
    // --- Label selection. ---
    let mut taken: Vec<(Vec<String>, Vec<String>)> = Vec::new();
    let mut chosen: Vec<(Label, &Combo, bool)> = Vec::new();
    for label in Label::ALL {
        let qualifying: Vec<&Combo> = combos.iter().filter(|c| qualifies(label, c)).collect();
        let mut ranked: Vec<&Combo> = qualifying
            .iter()
            .copied()
            .filter(|c| c.cash <= cap && !taken.contains(&c.distinct_key()))
            .collect();
        ranked.sort_by(|a, b| label_cmp(label, a, b));
        let mut fallback = false;
        let mut pick = ranked.first().copied();
        if let Some(cid) = opts.model_ranking.as_ref().and_then(|m| m.get(&label)) {
            match ranked.iter().find(|c| &c.id == cid) {
                Some(c) => {
                    pick = Some(*c);
                    out.model_notes.push(ModelRankingNote {
                        label,
                        candidate_id: cid.clone(),
                        accepted: true,
                        reason: "Eligible, within cap and distinct".into(),
                    });
                }
                None => {
                    fallback = true;
                    let why = if !combos.iter().any(|c| &c.id == cid) {
                        "Unknown or infeasible candidate"
                    } else if !qualifying.iter().any(|c| &c.id == cid) {
                        "Candidate does not meet this label's qualifying rule"
                    } else if combos.iter().any(|c| &c.id == cid && c.cash > cap) {
                        "Candidate is over the cash cap"
                    } else {
                        "Candidate duplicates an earlier label"
                    };
                    out.model_notes.push(ModelRankingNote {
                        label,
                        candidate_id: cid.clone(),
                        accepted: false,
                        reason: why.into(),
                    });
                }
            }
        }
        match pick {
            Some(c) => {
                taken.push(c.distinct_key());
                chosen.push((label, c, fallback));
            }
            None => out.missing_labels.push(missing_reason(
                label,
                &qualifying,
                !combos.is_empty(),
                &taken,
                cap,
                &trip.currency,
                infeasible_kind.as_deref(),
                &schedule_failures,
                evidence_gap,
            )),
        }
    }

    // --- Materialize variants. ---
    let value_combo = chosen
        .iter()
        .find(|(l, _, _)| *l == Label::Value)
        .map(|(_, c, _)| *c);
    for (rank, (label, c, fallback)) in chosen.iter().enumerate() {
        out.variants.push(materialize(
            cat,
            trip,
            opts,
            *label,
            rank as u32 + 1,
            c,
            *fallback,
            value_combo,
            &out.exclusions,
        ));
    }
    out.stage_counts.push(StageCount {
        stage: "validation".into(),
        candidates: Label::ALL.len() as u64,
        accepted: out.variants.len() as u64,
        excluded: out.missing_labels.len() as u64,
    });
    out
}

fn make_combo<'a>(
    cat: &'a Catalog,
    start: NaiveDate,
    picks: Vec<&'a Offer>,
    children: &BTreeMap<&str, Vec<&'a Offer>>,
    schedule: ScheduledPlan,
) -> Combo<'a> {
    let mut attached: Vec<&Offer> = Vec::new();
    for p in &picks {
        if let Some(ch) = children.get(p.id.as_str()) {
            attached.extend(ch.iter().copied());
        }
    }
    attached.sort_by(|a, b| a.id.cmp(&b.id));
    let cash: i64 = picks
        .iter()
        .filter(|o| o.included_in_cash)
        .map(|o| o.party_total_minor)
        .sum::<i64>()
        + attached
            .iter()
            .filter(|o| o.kind == OfferKind::MandatoryFee && o.included_in_cash)
            .map(|o| o.party_total_minor)
            .sum::<i64>();
    let holds: i64 = attached
        .iter()
        .filter(|o| o.kind == OfferKind::Hold)
        .map(|o| o.party_total_minor)
        .sum();
    let transfer_minutes = picks
        .iter()
        .filter_map(|o| o.attributes.transfer_minutes)
        .sum();
    let interest = picks
        .iter()
        .filter_map(|o| o.attributes.interest_score)
        .sum();
    let stalest = picks.iter().map(|o| o.checked_at).min().unwrap_or_default();
    let mut sorted_ids: Vec<String> = picks.iter().map(|o| o.id.clone()).collect();
    sorted_ids.sort();
    let flexible_ok = picks
        .iter()
        .find(|o| o.kind == OfferKind::Lodging)
        .is_some_and(|l| {
            l.attributes.refundable == Some(true)
                && crate::policy::supported_clause(cat, l).is_some()
        });
    Combo {
        id: candidate_id(start, &sorted_ids),
        start,
        picks,
        attached,
        cash,
        holds,
        transfer_minutes,
        interest,
        stalest,
        sorted_ids,
        schedule,
        flexible_ok,
    }
}

fn qualifies(label: Label, c: &Combo) -> bool {
    match label {
        Label::Value | Label::Balanced => true,
        Label::FlexibleComfort => c.flexible_ok,
        Label::InterestLed => c.interest > 0,
    }
}

fn tie(a: &Combo, b: &Combo) -> std::cmp::Ordering {
    b.stalest
        .cmp(&a.stalest)
        .then(a.sorted_ids.cmp(&b.sorted_ids))
}

fn label_cmp(label: Label, a: &Combo, b: &Combo) -> std::cmp::Ordering {
    match label {
        Label::Value | Label::FlexibleComfort => a.cash.cmp(&b.cash).then_with(|| tie(a, b)),
        Label::Balanced => {
            let sa = a.cash + a.transfer_minutes * 100;
            let sb = b.cash + b.transfer_minutes * 100;
            sa.cmp(&sb).then_with(|| tie(a, b))
        }
        Label::InterestLed => b
            .interest
            .cmp(&a.interest)
            .then(a.cash.cmp(&b.cash))
            .then_with(|| tie(a, b)),
    }
}

#[allow(clippy::too_many_arguments)]
fn missing_reason(
    label: Label,
    qualifying: &[&Combo],
    any_combos: bool,
    taken: &[(Vec<String>, Vec<String>)],
    cap: i64,
    currency: &str,
    infeasible_kind: Option<&str>,
    schedule_failures: &BTreeMap<String, u64>,
    evidence_gap: bool,
) -> MissingLabel {
    let distinct_over: Vec<&&Combo> = qualifying
        .iter()
        .filter(|c| c.cash > cap && !taken.contains(&c.distinct_key()))
        .collect();
    // Report the plan this label's own ranking would pick (e.g. Interest-led prefers the
    // highest interest score over the lowest cash), not merely the cheapest over-cap plan.
    if let Some(best) = distinct_over.iter().min_by(|a, b| label_cmp(label, a, b)) {
        return MissingLabel {
            label,
            reason_code: MissingReason::OverCap,
            reason: format!(
                "The best {} plan costs {}, above the {} cap.",
                label.display(),
                format_minor(best.cash, currency),
                format_minor(cap, currency)
            ),
        };
    }
    if qualifying.iter().any(|c| c.cash <= cap) {
        return MissingLabel {
            label,
            reason_code: MissingReason::NoDistinctChoice,
            reason: format!(
                "Every qualifying {} plan repeats an earlier plan's offers and stops.",
                label.display()
            ),
        };
    }
    if any_combos && label == Label::FlexibleComfort {
        return MissingLabel {
            label,
            reason_code: MissingReason::NoRefundableLodging,
            reason: "No refundable room with cancellation terms on file.".into(),
        };
    }
    let detail = infeasible_kind
        .map(str::to_string)
        .or_else(|| schedule_failures.keys().next().cloned())
        .map(|d| format!(" ({d})"))
        .unwrap_or_default();
    if any_combos {
        return MissingLabel {
            label,
            reason_code: MissingReason::Infeasible,
            reason: format!(
                "No feasible plan meets the {} rule{detail}.",
                label.display()
            ),
        };
    }
    if evidence_gap {
        return MissingLabel {
            label,
            reason_code: MissingReason::InsufficientEvidence,
            reason: format!(
                "No feasible plan: required evidence is missing for excluded items{detail}."
            ),
        };
    }
    MissingLabel {
        label,
        reason_code: MissingReason::Infeasible,
        reason: format!("No feasible plan{detail}."),
    }
}

fn line_id(offer_id: &str) -> String {
    format!("ln-{offer_id}")
}

fn cost_line(o: &Offer, parent: Option<&str>) -> CostLine {
    CostLine {
        line_id: line_id(&o.id),
        offer_id: o.id.clone(),
        line_type: o.kind,
        title: o.title.clone(),
        party_total_minor: o.party_total_minor,
        currency: o.currency.clone(),
        price_label: o.price_label,
        checked_at: o.checked_at,
        expires_at: o.expires_at,
        local_zone: o.local_zone.clone(),
        supplier_url: o.supplier_url.clone(),
        // Holds never count in cash.
        included_in_cash: o.kind != OfferKind::Hold && o.included_in_cash,
        parent_line_id: parent.map(line_id),
    }
}

#[allow(clippy::too_many_arguments)]
fn materialize(
    _cat: &Catalog,
    trip: &NormalizedTrip,
    opts: &PlanOptions,
    label: Label,
    rank: u32,
    c: &Combo,
    fallback: bool,
    value: Option<&Combo>,
    exclusions: &[Exclusion],
) -> Variant {
    let mut lines: Vec<CostLine> = c.picks.iter().map(|o| cost_line(o, None)).collect();
    lines.extend(
        c.attached
            .iter()
            .map(|o| cost_line(o, o.parent_offer_id.as_deref())),
    );
    // TP-03 order: party total asc, last checked desc, offer id asc.
    lines.sort_by(|a, b| {
        a.party_total_minor
            .cmp(&b.party_total_minor)
            .then(b.checked_at.cmp(&a.checked_at))
            .then(a.offer_id.cmp(&b.offer_id))
    });

    let mut offer_ids: Vec<String> = c.picks.iter().map(|o| o.id.clone()).collect();
    offer_ids.extend(c.attached.iter().map(|o| o.id.clone()));

    let mut parts: Vec<&str> = vec![opts.run_seed.as_str(), label.as_str()];
    parts.extend(c.sorted_ids.iter().map(String::as_str));
    let start_s = c.start.to_string();
    parts.push(&start_s);
    let variant_id = uuid_from(&parts);

    let mut tradeoffs: Vec<Tradeoff> = Vec::new();
    if let Some(v) = value
        && v.id != c.id
    {
        let dcash = c.cash - v.cash;
        let dmin = v.transfer_minutes - c.transfer_minutes;
        let mut text = format!(
            "Costs {} more than Value",
            format_minor(dcash, &trip.currency)
        );
        if dmin > 0 {
            text.push_str(&format!(" for {dmin} fewer transfer minutes"));
        } else if dmin < 0 {
            text.push_str(&format!(" with {} more transfer minutes", -dmin));
        }
        if c.interest > v.interest {
            text.push_str(&format!(
                " and a higher interest score ({} vs {})",
                c.interest, v.interest
            ));
        }
        text.push('.');
        tradeoffs.push(Tradeoff {
            key: "cost".into(),
            text,
        });
    }
    if let Some(l) = c.lodging()
        && l.attributes.refundable != Some(true)
        && (trip.prefers("refundable") || label == Label::Value)
    {
        let text = match l.attributes.refundable {
            Some(false) => format!("{} is non-refundable.", l.title),
            _ => format!("Cancellation terms for {} are unknown.", l.title),
        };
        tradeoffs.push(Tradeoff {
            key: "refundable".into(),
            text,
        });
    }
    if trip.prefers("slow_pace") && c.transfer_minutes >= 90 {
        tradeoffs.push(Tradeoff {
            key: "slow_pace".into(),
            text: format!(
                "{} minutes of airport transfers for the party.",
                c.transfer_minutes
            ),
        });
    }
    tradeoffs.extend(c.schedule.tradeoffs.iter().cloned());

    Variant {
        variant_id,
        label,
        rank,
        cash_total_minor: c.cash,
        holds_total_minor: c.holds,
        currency: trip.currency.clone(),
        offer_ids,
        stop_ids: c.schedule.stop_ids.clone(),
        cost_lines: lines,
        days: c.schedule.days.clone(),
        tradeoffs,
        exclusions: exclusions.to_vec(),
        fallback,
    }
}
