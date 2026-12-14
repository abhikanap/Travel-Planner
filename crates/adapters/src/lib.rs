//! tp-adapters — model port and external integrations (specs/000-interfaces.md §6).
//!
//! * [`ModelPort`] is the seam the worker calls.
//! * [`FixtureReplay`] (profile `fixture`) replays checked-in responses by task + input hash.
//! * [`LocalCodex`] (profile `local-codex`) runs `codex exec` on this machine with the
//!   operator's ChatGPT sign-in, in a fresh temporary directory, with a schema-constrained answer.
//! * [`model_port_from_env`] picks one from `MODEL_PROVIDER=fixture|local-codex`.
//!
//! Every output is re-validated in Rust against the task schema; callers must additionally run
//! [`validate_against_candidates`] / [`validate_clause_ids`] against the evidence they supplied.
use std::sync::Arc;
use std::time::Duration;

pub mod canonical;
pub mod codex;
pub mod replay;
pub mod schema;
pub mod tasks;
pub mod worked_case;

pub use canonical::{canonical_json, input_hash};
pub use codex::{CodexInfo, LocalCodex, LocalCodexConfig, TESTED_CODEX_VERSION};
pub use replay::{FixtureReplay, ReplayEntry, record_entry};
pub use tasks::{
    CandidateSummary, ClauseRef, EXPLAIN_CLAUSE, ExplainClauseInput, LABELS, PROPOSE_CANDIDATES,
    PartyConstraints, ProposeCandidatesInput, SCHEMA_VERSION, TaskSpec, task_spec,
    validate_against_candidates, validate_clause_ids, validate_output,
};

#[derive(Debug, Clone)]
pub struct ModelRequest {
    pub task: String,
    pub schema_version: String,
    pub input: serde_json::Value,
    pub evidence_ids: Vec<String>,
    pub timeout: Duration,
}

#[derive(Debug, Clone)]
pub struct ModelResponse {
    pub output: serde_json::Value,
    pub model_id: Option<String>,
    pub latency_ms: u64,
}

#[derive(Debug, Clone, thiserror::Error)]
pub enum ModelError {
    #[error("model call timed out")]
    Timeout,
    #[error("model provider throttled the call")]
    Throttled,
    #[error("model unavailable: {0}")]
    Unavailable(String),
    #[error("model refused: {0}")]
    Refused(String),
    #[error("invalid model output: {0}")]
    InvalidOutput(String),
}

impl ModelError {
    /// Stable short code for run manifests / `model.outcome` (anything but `ok`).
    pub fn outcome_code(&self) -> &'static str {
        match self {
            ModelError::Timeout => "timeout",
            ModelError::Throttled => "throttled",
            ModelError::Unavailable(_) => "unavailable",
            ModelError::Refused(_) => "refused",
            ModelError::InvalidOutput(_) => "invalid_output",
        }
    }
}

#[async_trait::async_trait]
pub trait ModelPort: Send + Sync {
    fn profile(&self) -> &str;
    async fn call(&self, req: ModelRequest) -> Result<ModelResponse, ModelError>;
}

/// Profile names accepted in `MODEL_PROVIDER`.
pub const PROFILE_FIXTURE: &str = "fixture";
pub const PROFILE_LOCAL_CODEX: &str = "local-codex";

/// Default replay directory, relative to the repository root.
pub const DEFAULT_REPLAY_DIR: &str = "fixtures/model-replay/nyc-v1";

/// Build the model port from the environment.
///
/// * `MODEL_PROVIDER` — `fixture` (default) or `local-codex`.
/// * `TP_MODEL_REPLAY_DIR` — replay directory for `fixture` (default [`DEFAULT_REPLAY_DIR`]).
/// * `local-codex` reads [`LocalCodexConfig::from_env`] (`TP_CODEX_BIN`, `TP_CODEX_PROFILE`,
///   `CODEX_MODEL`, `CODEX_MODEL_FALLBACKS`, ...).
pub fn model_port_from_env() -> anyhow::Result<Arc<dyn ModelPort>> {
    let provider = std::env::var("MODEL_PROVIDER").unwrap_or_else(|_| PROFILE_FIXTURE.into());
    match provider.trim() {
        "" | PROFILE_FIXTURE => {
            let dir = std::env::var("TP_MODEL_REPLAY_DIR")
                .unwrap_or_else(|_| DEFAULT_REPLAY_DIR.to_string());
            Ok(Arc::new(FixtureReplay::load(dir)?))
        }
        PROFILE_LOCAL_CODEX => Ok(Arc::new(LocalCodex::new(LocalCodexConfig::from_env()))),
        other => anyhow::bail!(
            "unknown MODEL_PROVIDER {other:?}; expected {PROFILE_FIXTURE} or {PROFILE_LOCAL_CODEX}"
        ),
    }
}
