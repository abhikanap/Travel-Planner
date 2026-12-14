//! tp-store: PostgreSQL schema, fixture seeding and owner-scoped CRUD for Travel Planner.
//!
//! See `specs/000-interfaces.md` §5 and `docs/contracts.md`. All queries are runtime
//! `sqlx::query`/`query_as` (no compile-time macros), so builds never need a live database.

pub mod db;
pub mod error;
pub mod events;
pub mod runs;
pub mod seed;
pub mod selection;
pub mod trips;
pub mod jobs;

pub use db::{LOCAL_OWNER, MIGRATOR, connect, ensure_owner, migrate};
pub use error::{StoreError, StoreResult};
pub use events::{
    EventKind, EventPage, MAX_EVENT_PAGE, NewEvent, RunEvent, Stage, append_event, append_event_tx,
    list_events,
};
pub use jobs::{
    EvidenceRef, FailOutcome, FenceReason, JobError, JobResult, Lease, NewVariant, SweepReport,
    append_event_fenced, claim_next, claim_next_with_deadline, commit_result_fenced,
    fail_or_requeue, heartbeat, sweep_expired,
};
pub use runs::{
    CreateRunOutcome, Run, RunResult, RunState, RunStatus, VariantRow, cancel_run, create_run,
    get_run, get_variants,
};
pub use seed::{SeedReport, seed_fixtures, table_counts};
pub use selection::{Selection, get_selection, put_selection};
pub use trips::{Trip, create_trip, delete_trip, get_trip, parse_if_match, patch_trip};

/// Re-exported so callers do not need a direct sqlx dependency for the pool type.
pub use sqlx::PgPool;
