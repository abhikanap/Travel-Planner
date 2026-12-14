//! Worker configuration from the environment.

use std::path::PathBuf;
use std::time::Duration;

use chrono::{DateTime, FixedOffset};

pub const DEFAULT_FIXTURES_DIR: &str = "fixtures/nyc/v1";
pub const DEFAULT_CLOCK: &str = "2026-12-13T15:00:00-05:00";

#[derive(Debug, Clone)]
pub struct WorkerConfig {
    /// `TP_WORKER_ID` (default `worker-<pid>`), stored as `run.lease_owner`.
    pub worker_id: String,
    /// `TP_FIXTURES_DIR` (default `fixtures/nyc/v1`).
    pub fixtures_dir: PathBuf,
    /// `TP_FIXTURE_CLOCK` (default `2026-12-13T15:00:00-05:00`): frozen clock for horizon and
    /// offer freshness. Its local date is "today" for the brief check.
    pub clock: DateTime<FixedOffset>,
    /// `TP_STAGE_DELAY_MS` (default 0): artificial pause after each `stage_started`.
    pub stage_delay: Duration,
    /// `TP_LEASE_MS` (default 60000).
    pub lease: Duration,
    /// `TP_HEARTBEAT_MS` (default 15000).
    pub heartbeat: Duration,
    /// `TP_DEADLINE_MS` (default 300000): overall deadline set on first claim.
    pub deadline: Duration,
    /// `TP_MODEL_TIMEOUT_MS` (default 10000 for fixture, 180000 for local-codex).
    pub model_timeout: Duration,
    /// `TP_POLL_MS` (default 500): idle wait between empty claims.
    pub idle_poll: Duration,
    /// `TP_RECORD_REPLAY=1`: write successful live `propose_candidates` answers as replay entries
    /// into `TP_MODEL_REPLAY_DIR` (default `fixtures/model-replay/nyc-v1`).
    pub record_replay_dir: Option<PathBuf>,
}

fn env_ms(name: &str, default: u64) -> anyhow::Result<Duration> {
    match std::env::var(name) {
        Ok(v) if !v.trim().is_empty() => Ok(Duration::from_millis(
            v.trim()
                .parse()
                .map_err(|e| anyhow::anyhow!("{name}={v:?}: {e}"))?,
        )),
        _ => Ok(Duration::from_millis(default)),
    }
}

impl WorkerConfig {
    pub fn from_env() -> anyhow::Result<Self> {
        let clock_s = std::env::var("TP_FIXTURE_CLOCK").unwrap_or_else(|_| DEFAULT_CLOCK.into());
        let clock = DateTime::parse_from_rfc3339(clock_s.trim())
            .map_err(|e| anyhow::anyhow!("TP_FIXTURE_CLOCK={clock_s:?}: {e}"))?;
        let codex = std::env::var("MODEL_PROVIDER").is_ok_and(|p| p.trim() == "local-codex");
        let record = std::env::var("TP_RECORD_REPLAY").is_ok_and(|v| v == "1" || v == "true");
        Ok(WorkerConfig {
            worker_id: std::env::var("TP_WORKER_ID")
                .unwrap_or_else(|_| format!("worker-{}", std::process::id())),
            fixtures_dir: std::env::var("TP_FIXTURES_DIR")
                .unwrap_or_else(|_| DEFAULT_FIXTURES_DIR.into())
                .into(),
            clock,
            stage_delay: env_ms("TP_STAGE_DELAY_MS", 0)?,
            lease: env_ms("TP_LEASE_MS", 60_000)?,
            heartbeat: env_ms("TP_HEARTBEAT_MS", 15_000)?,
            deadline: env_ms("TP_DEADLINE_MS", 300_000)?,
            model_timeout: env_ms("TP_MODEL_TIMEOUT_MS", if codex { 180_000 } else { 10_000 })?,
            idle_poll: env_ms("TP_POLL_MS", 500)?,
            record_replay_dir: record.then(|| {
                std::env::var("TP_MODEL_REPLAY_DIR")
                    .unwrap_or_else(|_| tp_adapters::DEFAULT_REPLAY_DIR.into())
                    .into()
            }),
        })
    }

    /// Defaults without reading the environment (tests).
    pub fn for_tests(worker_id: &str, fixtures_dir: PathBuf) -> Self {
        WorkerConfig {
            worker_id: worker_id.into(),
            fixtures_dir,
            clock: DateTime::parse_from_rfc3339(DEFAULT_CLOCK).expect("clock"),
            stage_delay: Duration::ZERO,
            lease: Duration::from_secs(60),
            heartbeat: Duration::from_secs(15),
            deadline: Duration::from_secs(300),
            model_timeout: Duration::from_secs(10),
            idle_poll: Duration::from_millis(100),
            record_replay_dir: None,
        }
    }
}
