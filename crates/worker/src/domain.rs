//! [`Planner`] over `tp_domain` (000 §2): `Catalog::load` once, `validate_brief`, `plan`.

use std::collections::{BTreeMap, HashMap};
use std::path::Path;

use chrono::{DateTime, NaiveDate, Utc};
use serde_json::Value;
use tp_domain::{Catalog, Label, NormalizedTrip, PlanOptions, TripBrief};

use crate::planner::{
    BriefError, Candidate, CatalogCounts, OfferInfo, PlanResult, Planner, StageCount,
};

pub struct DomainPlanner {
    catalog: Catalog,
}

impl DomainPlanner {
    /// Load the fixture catalog (once, at worker start).
    pub fn load(dir: &Path) -> anyhow::Result<Self> {
        Ok(DomainPlanner {
            catalog: Catalog::load(dir)?,
        })
    }

    pub fn catalog(&self) -> &Catalog {
        &self.catalog
    }
}

fn label_from(s: &str) -> Option<Label> {
    Label::ALL.into_iter().find(|l| l.as_str() == s)
}

fn to_json<T: serde::Serialize>(v: &T) -> Value {
    serde_json::to_value(v).expect("domain types serialize")
}

impl Planner for DomainPlanner {
    type Trip = NormalizedTrip;

    fn check_brief(
        &self,
        brief: &Value,
        today_local: NaiveDate,
    ) -> Result<NormalizedTrip, Vec<BriefError>> {
        let parsed: TripBrief = serde_json::from_value(brief.clone()).map_err(|e| {
            vec![BriefError {
                code: "invalid_request".into(),
                field: String::new(),
                message: format!("stored brief does not parse: {e}"),
            }]
        })?;
        tp_domain::validate_brief(&parsed, today_local).map_err(|errs| {
            errs.into_iter()
                .map(|e| {
                    let v = to_json(&e);
                    BriefError {
                        code: v["code"].as_str().unwrap_or("invalid_request").to_string(),
                        field: e.field,
                        message: e.message,
                    }
                })
                .collect()
        })
    }

    fn plan(
        &self,
        trip: &NormalizedTrip,
        ranking: Option<&BTreeMap<String, String>>,
        run_seed: &str,
        now: DateTime<Utc>,
    ) -> PlanResult {
        let model_ranking: Option<HashMap<Label, String>> = ranking.map(|r| {
            r.iter()
                .filter_map(|(k, v)| label_from(k).map(|l| (l, v.clone())))
                .collect()
        });
        let opts = PlanOptions {
            run_seed: run_seed.to_string(),
            model_ranking,
            now: Some(now),
            ..Default::default()
        };
        let out = tp_domain::plan(&self.catalog, trip, &opts);
        PlanResult {
            variants: out.variants.iter().map(to_json).collect(),
            missing_labels: out.missing_labels.iter().map(to_json).collect(),
            warnings: out.warnings.iter().map(to_json).collect(),
            exclusions: out.exclusions.len() as u64,
            stage_counts: out
                .stage_counts
                .iter()
                .map(|s| StageCount {
                    stage: s.stage.clone(),
                    candidates: s.candidates,
                    accepted: s.accepted,
                    excluded: s.excluded,
                })
                .collect(),
            candidates: out
                .candidates
                .iter()
                .map(|c| Candidate {
                    candidate_id: c.candidate_id.clone(),
                    offer_ids: c.offer_ids.clone(),
                    cash_total_minor: c.cash_total_minor,
                    holds_total_minor: c.holds_total_minor,
                    transfer_minutes: c.transfer_minutes,
                    interest_score: c.interest_score,
                    within_cap: c.within_cap,
                    qualifies: c.qualifies.iter().map(|l| l.as_str().to_string()).collect(),
                })
                .collect(),
        }
    }

    fn offer(&self, id: &str) -> Option<OfferInfo> {
        let o = self
            .catalog
            .offers
            .iter()
            .filter(|o| o.id == id)
            .max_by_key(|o| o.version)?;
        Some(OfferInfo {
            id: o.id.clone(),
            version: o.version as i32,
            kind: o.kind.as_str().to_string(),
            refundable: o.attributes.refundable,
            clause_ids: self
                .catalog
                .clauses
                .iter()
                .filter(|c| c.offer_id == o.id && c.offer_version.is_none_or(|v| v == o.version))
                .map(|c| c.id.clone())
                .collect(),
        })
    }

    fn counts(&self) -> CatalogCounts {
        CatalogCounts {
            offers: self.catalog.offers.len() as u64,
            places: self.catalog.places.len() as u64,
            routes: self.catalog.routes.len() as u64,
            clauses: self.catalog.clauses.len() as u64,
        }
    }

    fn manifest_digest(&self) -> Option<String> {
        self.catalog
            .manifest
            .as_ref()
            .and_then(|m| m.digest.clone())
    }
}
