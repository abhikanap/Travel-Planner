//! Seed catalog types and the loader for `fixtures/nyc/v1/` (000 §3).
//!
//! Unknown extra fields are tolerated everywhere; most fields are optional so a fixture
//! that omits a value deserializes to "unknown" rather than failing.

use std::collections::BTreeMap;
use std::path::Path;

use anyhow::Context;
use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Deserializer, Serialize};
use serde_json::Value;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OfferKind {
    Transport,
    Lodging,
    Meals,
    Admissions,
    Transfers,
    MandatoryFee,
    Hold,
}

impl OfferKind {
    /// Kinds enumerated one-per-combination, in stable order (000 §3 label rule).
    pub const ENUMERATED: [OfferKind; 5] = [
        OfferKind::Transport,
        OfferKind::Lodging,
        OfferKind::Meals,
        OfferKind::Transfers,
        OfferKind::Admissions,
    ];
    pub fn as_str(self) -> &'static str {
        match self {
            OfferKind::Transport => "transport",
            OfferKind::Lodging => "lodging",
            OfferKind::Meals => "meals",
            OfferKind::Admissions => "admissions",
            OfferKind::Transfers => "transfers",
            OfferKind::MandatoryFee => "mandatory_fee",
            OfferKind::Hold => "hold",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PriceLabel {
    Quote,
    Estimate,
    RefundableHold,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct DateSpan {
    pub start: NaiveDate,
    pub end: NaiveDate,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct OfferParty {
    #[serde(default, deserialize_with = "de_count")]
    pub adults: u32,
    #[serde(default, deserialize_with = "de_count")]
    pub children: u32,
    #[serde(default, deserialize_with = "de_count")]
    pub rooms: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct OfferAttributes {
    #[serde(default)]
    pub refundable: Option<bool>,
    #[serde(default)]
    pub comfort: Option<i64>,
    #[serde(default)]
    pub transfer_minutes: Option<i64>,
    #[serde(default)]
    pub interest_tags: Vec<String>,
    #[serde(default)]
    pub interest_score: Option<i64>,
    #[serde(default)]
    pub place_id: Option<String>,
    #[serde(default)]
    pub depart_local: Option<String>,
    #[serde(default)]
    pub arrive_local: Option<String>,
    #[serde(default)]
    pub airport: Option<String>,
    /// Lodging: most travelers the room holds; below party size → excluded.
    #[serde(default)]
    pub max_occupancy: Option<u32>,
    #[serde(default)]
    pub rate_class: Option<String>,
    /// Return-leg departure (not named in 000 §3; also read from any `*return*` key in `extra`).
    #[serde(default, alias = "return_local", alias = "return_departure_local")]
    pub return_depart_local: Option<String>,
    #[serde(default)]
    pub return_arrive_local: Option<String>,
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
}

impl OfferAttributes {
    /// Return-leg departure local time, from the named field or any `*return*` string field.
    pub fn return_departure(&self) -> Option<String> {
        if let Some(v) = &self.return_depart_local {
            return Some(v.clone());
        }
        self.extra.iter().find_map(|(k, v)| {
            if k.contains("return") && !k.contains("arrive") {
                match v {
                    Value::String(s) if crate::time::parse_local(s).is_some() => Some(s.clone()),
                    Value::Object(m) => m
                        .get("depart_local")
                        .and_then(|x| x.as_str())
                        .map(str::to_string),
                    _ => None,
                }
            } else {
                None
            }
        })
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Offer {
    pub id: String,
    #[serde(default = "one", deserialize_with = "de_version")]
    pub version: u32,
    #[serde(default)]
    pub provider: String,
    pub kind: OfferKind,
    #[serde(default)]
    pub title: String,
    pub party_total_minor: i64,
    #[serde(default = "usd")]
    pub currency: String,
    pub price_label: PriceLabel,
    pub checked_at: DateTime<Utc>,
    #[serde(default)]
    pub expires_at: Option<DateTime<Utc>>,
    #[serde(default = "nyc")]
    pub local_zone: String,
    #[serde(default)]
    pub supplier_url: Option<String>,
    #[serde(default = "yes")]
    pub included_in_cash: bool,
    #[serde(default)]
    pub parent_offer_id: Option<String>,
    #[serde(default)]
    pub terms_version_id: Option<String>,
    #[serde(default)]
    pub dates: Option<DateSpan>,
    #[serde(default)]
    pub party: Option<OfferParty>,
    #[serde(default)]
    pub attributes: OfferAttributes,
    #[serde(default)]
    pub source_id: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct OpeningWindow {
    pub date: NaiveDate,
    pub open: String,
    pub close: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct Photo {
    #[serde(default)]
    pub file: String,
    #[serde(default)]
    pub credit: String,
    #[serde(default)]
    pub alt: String,
    #[serde(default)]
    pub licence: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct Place {
    pub id: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub borough: Option<String>,
    /// `poi | airport | lodging | terminal`; `None` is treated as `poi`.
    #[serde(default)]
    pub kind: Option<String>,
    /// `museum | restaurant | ...`; `null` in the fixture (non-poi places) becomes "".
    #[serde(default, deserialize_with = "de_null_string")]
    pub category: String,
    #[serde(default)]
    pub setting: Option<String>,
    #[serde(default)]
    pub duration_min: Option<i64>,
    #[serde(default)]
    pub reservation: Option<String>,
    #[serde(default)]
    pub cost_basis: Option<String>,
    #[serde(default)]
    pub cost_minor: Option<i64>,
    /// `None` = unknown.
    #[serde(default)]
    pub step_free: Option<bool>,
    #[serde(default, deserialize_with = "de_string_list")]
    pub dietary: Vec<String>,
    #[serde(default)]
    pub pet_friendly: Option<bool>,
    #[serde(default)]
    pub opening: Vec<OpeningWindow>,
    #[serde(default)]
    pub timed_entry: Option<String>,
    /// Latest admitted start time, `HH:MM`.
    #[serde(default)]
    pub last_entry: Option<String>,
    #[serde(default, deserialize_with = "de_string_list")]
    pub interest_tags: Vec<String>,
    #[serde(default, deserialize_with = "de_string_list")]
    pub meal_slots: Vec<String>,
    /// A place suited to the unscheduled rest row.
    #[serde(default)]
    pub rest_spot: Option<bool>,
    #[serde(default)]
    pub weather_alternative: Option<Value>,
    #[serde(default)]
    pub lat: Option<f64>,
    #[serde(default)]
    pub lon: Option<f64>,
    #[serde(default)]
    pub review_based: Option<bool>,
    #[serde(default)]
    pub photo: Option<Photo>,
    #[serde(default)]
    pub maps_query: Option<String>,
    #[serde(default)]
    pub source_id: Option<String>,
}

impl Place {
    /// True for visitable points of interest (not airports, hotels or terminals).
    pub fn is_poi(&self) -> bool {
        self.kind.as_deref().is_none_or(|k| k == "poi") && !self.category.is_empty()
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct Route {
    pub id: String,
    pub from_place: String,
    pub to_place: String,
    #[serde(default)]
    pub mode: String,
    pub minutes: i64,
    #[serde(default)]
    pub step_free: Option<bool>,
    #[serde(default = "yes")]
    pub available: bool,
    #[serde(default)]
    pub source_id: Option<String>,
    /// Buffer before this leg (minutes); defaults to the planner's stop buffer.
    #[serde(default)]
    pub buffer_min: Option<i64>,
    #[serde(default)]
    pub buffer_note: Option<String>,
    #[serde(default)]
    pub unavailable_reason: Option<String>,
    /// Scheduled departures (`HH:MM` local, or full local datetimes) for fixed-timetable
    /// legs such as ferries; empty = leave whenever (W04a, see `transit`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub departures_local: Vec<String>,
    /// Minutes the traveler must be at the terminal before a scheduled departure.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub boarding_buffer_min: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_departure_note: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct Clause {
    pub id: String,
    pub offer_id: String,
    #[serde(default, deserialize_with = "de_opt_version")]
    pub offer_version: Option<u32>,
    #[serde(default)]
    pub source_version_id: Option<String>,
    #[serde(default)]
    pub section: String,
    #[serde(default)]
    pub text: String,
    #[serde(default)]
    pub kind: String,
    #[serde(default)]
    pub cutoff_local: Option<String>,
    #[serde(default)]
    pub cutoff_zone: Option<String>,
    #[serde(default)]
    pub penalty_before_minor: Option<i64>,
    #[serde(default)]
    pub penalty_after_minor: Option<i64>,
    #[serde(default)]
    pub currency: Option<String>,
    #[serde(default)]
    pub conflict_group: Option<String>,
    #[serde(default)]
    pub source_id: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct Source {
    pub id: String,
    #[serde(default)]
    pub uri: Option<String>,
    #[serde(default)]
    pub publisher: Option<String>,
    #[serde(default)]
    pub captured_at: Option<String>,
    #[serde(default)]
    pub effective_from: Option<String>,
    #[serde(default)]
    pub effective_to: Option<String>,
    #[serde(default)]
    pub rights: Option<String>,
    #[serde(default)]
    pub content_sha256: Option<String>,
    #[serde(default)]
    pub locator: Option<Value>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct Manifest {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub clock: Option<String>,
    #[serde(default)]
    pub timezone: Option<String>,
    #[serde(default)]
    pub currency: Option<String>,
    #[serde(default)]
    pub files: BTreeMap<String, Value>,
    #[serde(default)]
    pub digest: Option<String>,
}

impl Manifest {
    /// Frozen clock as a UTC instant, if present and parseable (RFC 3339).
    pub fn clock_utc(&self) -> Option<DateTime<Utc>> {
        self.clock
            .as_deref()
            .and_then(|c| DateTime::parse_from_rfc3339(c).ok())
            .map(|d| d.with_timezone(&Utc))
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct RevisionReplace {
    pub offer_id: String,
    #[serde(default, deserialize_with = "de_opt_version")]
    pub from_version: Option<u32>,
    #[serde(default, deserialize_with = "de_opt_version")]
    pub to_version: Option<u32>,
}

/// A later quote revision (`revisions/*.json`): new offer versions, fees and clauses.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct Revision {
    pub id: String,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub effective_after: Option<DateTime<Utc>>,
    #[serde(default)]
    pub source_id: Option<String>,
    #[serde(default)]
    pub replaces: Vec<RevisionReplace>,
    #[serde(default)]
    pub offers: Vec<Offer>,
    #[serde(default)]
    pub clauses: Vec<Clause>,
}

/// The whole seed catalog held in memory.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct Catalog {
    #[serde(default)]
    pub manifest: Option<Manifest>,
    #[serde(default)]
    pub offers: Vec<Offer>,
    #[serde(default)]
    pub places: Vec<Place>,
    #[serde(default)]
    pub routes: Vec<Route>,
    #[serde(default)]
    pub clauses: Vec<Clause>,
    #[serde(default)]
    pub sources: Vec<Source>,
    #[serde(default)]
    pub notices: Vec<Value>,
    #[serde(default)]
    pub forecast: Vec<Value>,
    #[serde(default)]
    pub contacts: Vec<Value>,
    /// `revisions/*.json`: later quote revisions, NOT applied by [`Catalog::load`].
    /// Use [`Catalog::with_revisions`] / [`Catalog::with_revision`] for a new run that sees them.
    #[serde(default)]
    pub revisions: Vec<Revision>,
    /// `scenarios/*.json`, keyed by file stem.
    #[serde(default)]
    pub scenarios: BTreeMap<String, Value>,
}

fn read_json<T: for<'de> Deserialize<'de>>(path: &Path) -> anyhow::Result<T> {
    let text =
        std::fs::read_to_string(path).with_context(|| format!("reading {}", path.display()))?;
    serde_json::from_str(&text).with_context(|| format!("parsing {}", path.display()))
}

fn read_opt<T: for<'de> Deserialize<'de> + Default>(path: &Path) -> anyhow::Result<T> {
    if path.exists() {
        read_json(path)
    } else {
        Ok(T::default())
    }
}

/// Optional files may be a bare array or an object wrapping one; normalize to a Vec.
fn read_opt_values(path: &Path) -> anyhow::Result<Vec<Value>> {
    if !path.exists() {
        return Ok(Vec::new());
    }
    let v: Value = read_json(path)?;
    Ok(match v {
        Value::Array(a) => a,
        other => vec![other],
    })
}

impl Catalog {
    /// Load `offers/places/routes/clauses/sources.json` (required) plus the optional
    /// `manifest.json`, `notices.json`, `forecast.json`, `contacts.json`, `scenarios/*.json`.
    pub fn load(dir: &Path) -> anyhow::Result<Catalog> {
        let mut cat = Catalog {
            manifest: if dir.join("manifest.json").exists() {
                Some(read_json(&dir.join("manifest.json"))?)
            } else {
                None
            },
            offers: read_json(&dir.join("offers.json"))?,
            places: read_json(&dir.join("places.json"))?,
            routes: read_json(&dir.join("routes.json"))?,
            clauses: read_json(&dir.join("clauses.json"))?,
            sources: read_opt(&dir.join("sources.json"))?,
            notices: read_opt_values(&dir.join("notices.json"))?,
            forecast: read_opt_values(&dir.join("forecast.json"))?,
            contacts: read_opt_values(&dir.join("contacts.json"))?,
            revisions: Vec::new(),
            scenarios: BTreeMap::new(),
        };
        let rdir = dir.join("revisions");
        if rdir.is_dir() {
            let mut entries: Vec<_> = std::fs::read_dir(&rdir)?.filter_map(Result::ok).collect();
            entries.sort_by_key(|e| e.file_name());
            for e in entries {
                let p = e.path();
                if p.extension().and_then(|x| x.to_str()) == Some("json") {
                    cat.revisions.push(read_json(&p)?);
                }
            }
        }
        let sdir = dir.join("scenarios");
        if sdir.is_dir() {
            let mut entries: Vec<_> = std::fs::read_dir(&sdir)?.filter_map(Result::ok).collect();
            entries.sort_by_key(|e| e.file_name());
            for e in entries {
                let p = e.path();
                if p.extension().and_then(|x| x.to_str()) == Some("json") {
                    let stem = p
                        .file_stem()
                        .and_then(|s| s.to_str())
                        .unwrap_or_default()
                        .to_string();
                    cat.scenarios.insert(stem, read_json(&p)?);
                }
            }
        }
        Ok(cat)
    }

    /// A copy with every revision's offers and clauses added (latest versions then win).
    pub fn with_revisions(&self) -> Catalog {
        let mut c = self.clone();
        for r in &self.revisions {
            c.offers.extend(r.offers.iter().cloned());
            c.clauses.extend(r.clauses.iter().cloned());
        }
        c
    }

    /// A copy with one named revision applied; `None` if no such revision.
    pub fn with_revision(&self, id: &str) -> Option<Catalog> {
        let r = self.revisions.iter().find(|r| r.id == id)?;
        let mut c = self.clone();
        c.offers.extend(r.offers.iter().cloned());
        c.clauses.extend(r.clauses.iter().cloned());
        Some(c)
    }

    pub fn place(&self, id: &str) -> Option<&Place> {
        self.places.iter().find(|p| p.id == id)
    }

    /// Latest version of each offer id (optionally only versions checked at or before `as_of`,
    /// optionally pinned by `pins`).
    pub fn current_offers(
        &self,
        as_of: Option<DateTime<Utc>>,
        pins: Option<&std::collections::HashMap<String, u32>>,
    ) -> Vec<&Offer> {
        let mut best: BTreeMap<&str, &Offer> = BTreeMap::new();
        for o in &self.offers {
            if let Some(pin) = pins.and_then(|p| p.get(&o.id)) {
                if o.version != *pin {
                    continue;
                }
            } else if let Some(t) = as_of
                && o.checked_at > t
            {
                continue;
            }
            match best.get(o.id.as_str()) {
                Some(cur) if cur.version >= o.version => {}
                _ => {
                    best.insert(o.id.as_str(), o);
                }
            }
        }
        best.into_values().collect()
    }

    /// Clauses governing an offer version (a clause without `offer_version` applies to all).
    pub fn clauses_for(&self, offer_id: &str, version: Option<u32>) -> Vec<&Clause> {
        self.clauses
            .iter()
            .filter(|c| c.offer_id == offer_id)
            .filter(|c| match (c.offer_version, version) {
                (Some(cv), Some(v)) => cv == v,
                _ => true,
            })
            .collect()
    }
}

fn one() -> u32 {
    1
}
fn yes() -> bool {
    true
}
fn usd() -> String {
    "USD".into()
}
fn nyc() -> String {
    crate::time::DEFAULT_ZONE.into()
}

fn value_to_version(v: &Value) -> Option<u32> {
    match v {
        Value::Number(n) => n.as_u64().map(|x| x as u32),
        Value::String(s) => s.trim().trim_start_matches(['v', 'V']).parse().ok(),
        _ => None,
    }
}

fn de_version<'de, D: Deserializer<'de>>(d: D) -> Result<u32, D::Error> {
    let v = Value::deserialize(d)?;
    value_to_version(&v).ok_or_else(|| serde::de::Error::custom(format!("bad version {v}")))
}

fn de_opt_version<'de, D: Deserializer<'de>>(d: D) -> Result<Option<u32>, D::Error> {
    let v = Value::deserialize(d)?;
    if v.is_null() {
        return Ok(None);
    }
    value_to_version(&v)
        .map(Some)
        .ok_or_else(|| serde::de::Error::custom(format!("bad version {v}")))
}

/// A count given as a number, or as an array (e.g. children age bands) → its length.
fn de_count<'de, D: Deserializer<'de>>(d: D) -> Result<u32, D::Error> {
    let v = Value::deserialize(d)?;
    Ok(match v {
        Value::Number(n) => n.as_u64().unwrap_or(0) as u32,
        Value::Array(a) => a.len() as u32,
        _ => 0,
    })
}

fn de_null_string<'de, D: Deserializer<'de>>(d: D) -> Result<String, D::Error> {
    Ok(Option::<String>::deserialize(d)?.unwrap_or_default())
}

/// A list of strings, a single string, or null.
fn de_string_list<'de, D: Deserializer<'de>>(d: D) -> Result<Vec<String>, D::Error> {
    let v = Value::deserialize(d)?;
    Ok(match v {
        Value::Array(a) => a
            .into_iter()
            .filter_map(|x| x.as_str().map(str::to_string))
            .collect(),
        Value::String(s) => vec![s],
        _ => Vec::new(),
    })
}
