//! Typed store errors. `code()` maps each to the wire error codes in 000 §4.

use crate::runs::RunState;

pub type StoreResult<T> = Result<T, StoreError>;

#[derive(Debug, thiserror::Error)]
pub enum StoreError {
    /// Missing, or owned by another owner (inaccessible resources look absent).
    #[error("not found")]
    NotFound,
    /// Optimistic concurrency failure; `current` is the stored revision.
    #[error("stale revision (current revision is {current})")]
    StaleRevision { current: i64 },
    /// Same idempotency key reused with a different request body (or trip).
    #[error("idempotency key was already used with a different request")]
    IdempotencyConflict,
    /// The run has no published result yet (or ended without one).
    #[error("run result not available while run is {state}")]
    Pending { state: RunState },
    /// The run is terminal; further events are rejected.
    #[error("run is {state}; no further events are accepted")]
    Terminal { state: RunState },
    /// The request is well-formed but violates an invariant (e.g. selection of another trip's variant).
    #[error("invalid request: {0}")]
    Invalid(String),
    /// Fixture directory unreadable, malformed or failing its manifest hashes.
    #[error("fixture error: {0}")]
    Fixture(String),
    #[error(transparent)]
    Db(#[from] sqlx::Error),
}

impl From<sqlx::migrate::MigrateError> for StoreError {
    fn from(e: sqlx::migrate::MigrateError) -> Self {
        StoreError::Db(sqlx::Error::Migrate(Box::new(e)))
    }
}

impl StoreError {
    /// Wire error code (000 §4) for API mapping.
    pub fn code(&self) -> &'static str {
        match self {
            StoreError::NotFound => "not_found",
            StoreError::StaleRevision { .. } => "stale_revision",
            StoreError::IdempotencyConflict => "idempotency_conflict",
            StoreError::Pending { .. } => "pending",
            StoreError::Terminal { .. } => "run_terminal",
            StoreError::Invalid(_) => "invalid_request",
            StoreError::Fixture(_) => "fixture_invalid",
            StoreError::Db(_) => "internal",
        }
    }
}
