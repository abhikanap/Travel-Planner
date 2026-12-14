//! tp-domain: pure planning logic for the Travel Planner (see `specs/000-interfaces.md` §2).
//!
//! No I/O except [`Catalog::load`]. Everything else is deterministic given its inputs.

pub mod access;
pub mod blocking;
pub mod brief;
pub mod catalog;
pub mod horizon;
pub mod money;
pub mod paths;
pub mod planner;
pub mod policy;
pub mod schedule;
pub mod sessions;
pub mod testkit;
pub mod time;
pub mod transit;
pub mod wire;

pub use blocking::Blocking;
pub use brief::{
    Budget, DatesInput, ErrorCode, FieldError, NormalizedParty, NormalizedTrip, PartyInput,
    TripBrief, validate_brief,
};
pub use catalog::{
    Catalog, Clause, Manifest, Offer, OfferAttributes, OfferKind, OpeningWindow, Place, PriceLabel,
    Revision, Route, Source,
};
pub use horizon::horizon_last_day;
pub use money::format_minor;
pub use planner::{CandidateSummary, ModelRankingNote, PlanOptions, PlanOutcome, StageCount, plan};
pub use policy::{PolicyAnswer, PolicyQuestion, PolicyStatus, answer_policy};
pub use wire::{
    CostLine, DayPlan, DayRow, Exclusion, Label, MissingLabel, MissingReason, RowKind, Tradeoff,
    Variant, Warning,
};
