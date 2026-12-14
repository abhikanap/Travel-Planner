//! `tp-api` binary. Environment:
//! `DATABASE_URL` (required), `TP_API_ADDR` (default 127.0.0.1:8080, loopback),
//! `TP_WEB_DIST` (default apps/web/dist), `TP_FIXTURES_DIR` (default fixtures/nyc/v1),
//! `TP_FIXTURE_CLOCK` (default 2026-12-13T15:00:00-05:00), `TP_MIGRATE_ON_START=1`,
//! `TP_MAX_STREAMS` (default 64), `RUST_LOG`.

use std::net::SocketAddr;
use std::path::PathBuf;

use anyhow::Context;
use tp_api::{AppState, Config, DEFAULT_CLOCK, PolicyEngine};

fn env_or(name: &str, default: &str) -> String {
    std::env::var(name)
        .ok()
        .filter(|v| !v.is_empty())
        .unwrap_or_else(|| default.to_string())
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "info,tower_http=info,sqlx=warn".into()),
        )
        .init();

    let url = std::env::var("DATABASE_URL").context("DATABASE_URL is required")?;
    let addr: SocketAddr = env_or("TP_API_ADDR", "127.0.0.1:8080")
        .parse()
        .context("TP_API_ADDR")?;
    let web_dist = PathBuf::from(env_or("TP_WEB_DIST", "apps/web/dist"));
    let fixtures = PathBuf::from(env_or("TP_FIXTURES_DIR", "fixtures/nyc/v1"));
    let mut cfg = Config::with_clock(
        Config::parse_clock(&env_or("TP_FIXTURE_CLOCK", DEFAULT_CLOCK))
            .context("TP_FIXTURE_CLOCK")?,
    );
    if let Ok(n) = env_or("TP_MAX_STREAMS", "64").parse() {
        cfg.max_streams = n;
    }

    let pool = tp_store::connect(&url)
        .await
        .context("connect to DATABASE_URL")?;
    if env_or("TP_MIGRATE_ON_START", "0") == "1" {
        tp_store::migrate(&pool).await.context("migrate")?;
        tracing::info!("migrations applied");
    }
    let policy = PolicyEngine::load(&fixtures)?;
    tracing::info!(today = %cfg.today(), fixtures = %fixtures.display(), "catalog loaded");

    let state = AppState::new(pool, cfg, policy);
    let dist = web_dist
        .join("index.html")
        .is_file()
        .then_some(web_dist.as_path());
    if dist.is_none() {
        tracing::info!(dir = %web_dist.display(), "no web build; serving the API only");
    }
    let app = tp_api::app(state, dist);
    if !addr.ip().is_loopback() {
        tracing::warn!(%addr, "binding a non-loopback address in local (single-owner) mode");
    }
    let listener = tokio::net::TcpListener::bind(addr)
        .await
        .with_context(|| format!("bind {addr}"))?;
    tracing::info!(%addr, "tp-api listening");
    axum::serve(listener, app)
        .with_graceful_shutdown(async {
            let _ = tokio::signal::ctrl_c().await;
        })
        .await?;
    Ok(())
}
