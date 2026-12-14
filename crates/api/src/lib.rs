//! tp-api: the Travel Planner HTTP API and SSE lifecycle stream (`contracts/openapi.yaml`).
//!
//! * [`router`] builds the `/api/v1` routes plus `/healthz` and `/readyz`.
//! * [`app`] adds the static web build (`apps/web/dist`) with an SPA fallback.
//! * Every query is scoped to [`AppState::owner`]; in local mode that is
//!   [`tp_store::LOCAL_OWNER`]. A resource the owner cannot access is 404 `not_found`.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use axum::Router;
use axum::routing::{get, post};
use chrono::{DateTime, FixedOffset, NaiveDate};
use tokio::sync::Semaphore;
use tower_http::services::{ServeDir, ServeFile};
use tower_http::trace::TraceLayer;
use uuid::Uuid;

pub mod contracts;
pub mod domain_port;
pub mod error;
mod handlers;
mod stream;
pub mod wire;

pub use domain_port::PolicyEngine;
pub use error::{ApiError, ApiResult, ErrorItem};

/// Fixture clock of the worked case (000 §2).
pub const DEFAULT_CLOCK: &str = "2026-12-13T15:00:00-05:00";
/// Destination zone used to derive "today" from the clock.
pub const DEFAULT_ZONE: chrono_tz::Tz = chrono_tz::America::New_York;

/// Runtime knobs. Tests may shorten the intervals.
#[derive(Debug, Clone)]
pub struct Config {
    /// "Now" for horizon and quote-expiry checks (`TP_FIXTURE_CLOCK`).
    pub clock: DateTime<FixedOffset>,
    /// Concurrent SSE streams allowed (`TP_MAX_STREAMS`, default 64).
    pub max_streams: usize,
    /// How often an idle stream re-reads committed events (default 250 ms).
    pub poll_interval: Duration,
    /// Heartbeat comment interval (default 15 s).
    pub heartbeat: Duration,
    /// A stream is closed after this long; the client reconnects with Last-Event-ID (default 30 min).
    pub max_stream_age: Duration,
}

impl Config {
    pub fn with_clock(clock: DateTime<FixedOffset>) -> Config {
        Config {
            clock,
            max_streams: 64,
            poll_interval: Duration::from_millis(250),
            heartbeat: Duration::from_secs(15),
            max_stream_age: Duration::from_secs(30 * 60),
        }
    }

    pub fn parse_clock(s: &str) -> anyhow::Result<DateTime<FixedOffset>> {
        Ok(DateTime::parse_from_rfc3339(s)?)
    }

    /// Today's date in the destination zone (horizon D01 input).
    pub fn today(&self) -> NaiveDate {
        self.clock.with_timezone(&DEFAULT_ZONE).date_naive()
    }
}

impl Default for Config {
    fn default() -> Self {
        Config::with_clock(Config::parse_clock(DEFAULT_CLOCK).expect("default clock parses"))
    }
}

/// Shared handler state. `owner` is the session owner every query is scoped to.
#[derive(Clone)]
pub struct AppState {
    pub pool: tp_store::PgPool,
    pub owner: Uuid,
    pub cfg: Arc<Config>,
    pub policy: Arc<PolicyEngine>,
    pub streams: Arc<Semaphore>,
}

impl AppState {
    /// Local mode: owner = [`tp_store::LOCAL_OWNER`].
    pub fn new(pool: tp_store::PgPool, cfg: Config, policy: PolicyEngine) -> AppState {
        let streams = Arc::new(Semaphore::new(cfg.max_streams));
        AppState {
            pool,
            owner: tp_store::LOCAL_OWNER,
            cfg: Arc::new(cfg),
            policy: Arc::new(policy),
            streams,
        }
    }

    /// Same state acting for another owner. Internal only (tests, future session layer);
    /// there is deliberately no header or query parameter that selects an owner.
    pub fn for_owner(&self, owner: Uuid) -> AppState {
        AppState {
            owner,
            ..self.clone()
        }
    }
}

/// `/api/v1/*`, `/healthz` and `/readyz`.
pub fn router(state: AppState) -> Router {
    use handlers::*;
    let api = Router::new()
        .route("/trips", post(create_trip))
        .route(
            "/trips/{trip_id}",
            get(get_trip).patch(patch_trip).delete(delete_trip),
        )
        .route("/trips/{trip_id}/runs", post(create_run))
        .route(
            "/trips/{trip_id}/selection",
            get(get_selection).put(put_selection),
        )
        .route("/trips/{trip_id}/export", get(export_trip))
        .route("/runs/{run_id}", get(get_run))
        .route("/runs/{run_id}/events", get(list_events))
        .route("/runs/{run_id}/stream", get(stream::stream_events))
        .route("/runs/{run_id}/cancel", post(cancel_run))
        .route("/runs/{run_id}/variants", get(get_variants))
        .route("/runs/{run_id}/policy-answers", post(answer_policy))
        .fallback(api_not_found);
    Router::new()
        .nest("/api/v1", api)
        .route("/api/{*rest}", axum::routing::any(api_not_found))
        .route("/healthz", get(healthz))
        .route("/readyz", get(readyz))
        .layer(TraceLayer::new_for_http())
        .with_state(state)
}

/// [`router`] plus the static web build at `/` (SPA fallback to `index.html`) when `web_dist`
/// exists.
pub fn app(state: AppState, web_dist: Option<&Path>) -> Router {
    let r = router(state);
    match web_dist {
        Some(dir) if dir.join("index.html").is_file() => {
            let index: PathBuf = dir.join("index.html");
            r.fallback_service(ServeDir::new(dir).fallback(ServeFile::new(index)))
        }
        _ => r,
    }
}
