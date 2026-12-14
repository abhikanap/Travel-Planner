//! `tp-worker` binary. Env: DATABASE_URL, MODEL_PROVIDER, TP_FIXTURES_DIR, TP_MODEL_REPLAY_DIR,
//! TP_WORKER_ID, TP_FIXTURE_CLOCK, TP_STAGE_DELAY_MS (+ TP_LEASE_MS, TP_HEARTBEAT_MS,
//! TP_DEADLINE_MS, TP_MODEL_TIMEOUT_MS, TP_POLL_MS, TP_RECORD_REPLAY). `--once` processes at
//! most one run and exits. SIGINT/SIGTERM: stop claiming and finish the in-flight run; a second
//! signal releases the lease and exits.
//! `tp-worker enqueue <brief.json>` (dev helper) creates a trip and a queued run.

use std::sync::Arc;

use anyhow::Context;
use tokio::sync::watch;
use tp_worker::{Ctx, DomainPlanner, Iteration, WorkerConfig, run_loop, run_once};
use tracing_subscriber::EnvFilter;

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let json = std::env::var("TP_LOG_FORMAT").is_ok_and(|v| v == "json");
    let filter = EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info"));
    if json {
        tracing_subscriber::fmt()
            .with_env_filter(filter)
            .json()
            .init();
    } else {
        tracing_subscriber::fmt()
            .with_env_filter(filter)
            .with_writer(std::io::stderr)
            .init();
    }
    let args: Vec<String> = std::env::args().skip(1).collect();
    let once = args.iter().any(|a| a == "--once");
    let url = std::env::var("DATABASE_URL").context("DATABASE_URL is required")?;
    let pool = tp_store::connect(&url).await?;
    if args.first().map(String::as_str) == Some("enqueue") {
        // Dev helper: `tp-worker enqueue <brief.json>` creates a trip (local owner) and a queued run.
        let path = args
            .get(1)
            .context("usage: tp-worker enqueue <brief.json>")?;
        let brief: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(path)?)?;
        let trip = tp_store::create_trip(&pool, tp_store::LOCAL_OWNER, &brief, "1").await?;
        let key = uuid::Uuid::new_v4().to_string();
        let run = tp_store::create_run(
            &pool,
            tp_store::LOCAL_OWNER,
            trip.id,
            trip.revision,
            &key,
            "dev",
        )
        .await?
        .run;
        println!(
            "{}",
            serde_json::json!({"trip_id": trip.id, "run_id": run.id})
        );
        return Ok(());
    }
    let cfg = WorkerConfig::from_env()?;
    let planner = Arc::new(
        DomainPlanner::load(&cfg.fixtures_dir)
            .with_context(|| format!("loading catalog from {}", cfg.fixtures_dir.display()))?,
    );
    let model = tp_adapters::model_port_from_env()?;
    let ctx = Ctx {
        pool,
        planner,
        model,
        cfg,
    };

    let (stop_tx, stop_rx) = watch::channel(false);
    let (force_tx, force_rx) = watch::channel(false);
    tokio::spawn(async move {
        let mut count = 0;
        loop {
            wait_signal().await;
            count += 1;
            if count == 1 {
                tracing::info!(
                    "shutdown requested: finishing in-flight run (signal again to release it)"
                );
                let _ = stop_tx.send(true);
            } else {
                let _ = force_tx.send(true);
            }
        }
    });

    if once {
        let it = run_once(&ctx, force_rx).await?;
        tracing::info!(?it, "single iteration done");
        if it == Iteration::Idle {
            tracing::info!("no queued run");
        }
        return Ok(());
    }
    run_loop(&ctx, stop_rx, force_rx).await
}

async fn wait_signal() {
    #[cfg(unix)]
    {
        use tokio::signal::unix::{SignalKind, signal};
        let mut term = signal(SignalKind::terminate()).expect("SIGTERM handler");
        tokio::select! {
            _ = tokio::signal::ctrl_c() => {}
            _ = term.recv() => {}
        }
    }
    #[cfg(not(unix))]
    {
        let _ = tokio::signal::ctrl_c().await;
    }
}
