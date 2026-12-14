//! The seam between the worker and the domain crate.
//!
//! The pipeline speaks wire JSON (000 §4) plus a few plain structs, so it does not depend on the
//! domain's internal types. [`crate::domain::DomainPlanner`] implements [`Planner`] over
//! `tp_domain` (`validate_brief`, `Catalog::load`, `plan`).

use std::collections::BTreeMap;

use chrono::{DateTime, NaiveDate, Utc};
use serde_json::Value;

/// One brief-check error (000 §4 error envelope entry: `code`, `field`, `message`).
#[derive(Debug, Clone, PartialEq)]
pub struct BriefError {
    pub code: String,
    pub field: String,
    pub message: String,
}

/// Per-stage counts reported by the planner (`research | eligibility | scheduling | validation`).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct StageCount {
    pub stage: String,
    pub candidates: u64,
    pub accepted: u64,
    pub excluded: u64,
}

/// A feasible combination as the planner sees it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Candidate {
    pub candidate_id: String,
    /// The picked offers (one per kind), not holds or fees.
    pub offer_ids: Vec<String>,
    pub cash_total_minor: i64,
    pub holds_total_minor: i64,
    pub transfer_minutes: i64,
    pub interest_score: i64,
    pub within_cap: bool,
    /// Labels whose qualifying rule this candidate meets (stable label names).
    pub qualifies: Vec<String>,
}

/// Offer facts the worker needs for model input and evidence.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OfferInfo {
    pub id: String,
    pub version: i32,
    /// `transport | lodging | meals | admissions | transfers | mandatory_fee | hold`
    pub kind: String,
    pub refundable: Option<bool>,
    /// Clause IDs governing this offer version.
    pub clause_ids: Vec<String>,
}

/// Sizes of the loaded catalog (research tool rows).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct CatalogCounts {
    pub offers: u64,
    pub places: u64,
    pub routes: u64,
    pub clauses: u64,
}

/// Result of one `plan()` call in wire form.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct PlanResult {
    /// Variant wire objects (000 §4), in rank order.
    pub variants: Vec<Value>,
    /// `{label, reason_code, reason}` objects.
    pub missing_labels: Vec<Value>,
    /// `{code, message, ...}` objects.
    pub warnings: Vec<Value>,
    /// Items excluded because a required condition is unknown or unmet.
    pub exclusions: u64,
    pub stage_counts: Vec<StageCount>,
    pub candidates: Vec<Candidate>,
}

impl PlanResult {
    pub fn stage(&self, name: &str) -> StageCount {
        self.stage_counts
            .iter()
            .find(|s| s.stage == name)
            .cloned()
            .unwrap_or_else(|| StageCount {
                stage: name.into(),
                ..Default::default()
            })
    }
}

/// What the pipeline needs from the domain.
pub trait Planner: Send + Sync + 'static {
    /// Normalized trip, opaque to the worker.
    type Trip: Send + Sync;

    /// `validate_brief` on a stored request snapshot.
    fn check_brief(
        &self,
        brief: &Value,
        today_local: NaiveDate,
    ) -> Result<Self::Trip, Vec<BriefError>>;

    /// `plan()`; `ranking` maps label → planner candidate ID from a validated model proposal.
    fn plan(
        &self,
        trip: &Self::Trip,
        ranking: Option<&BTreeMap<String, String>>,
        run_seed: &str,
        now: DateTime<Utc>,
    ) -> PlanResult;

    fn offer(&self, id: &str) -> Option<OfferInfo>;
    fn counts(&self) -> CatalogCounts;
    /// Manifest digest of the loaded fixture catalog, if any.
    fn manifest_digest(&self) -> Option<String>;
}
