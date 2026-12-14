//! Worker loop: sweep, claim, heartbeat, process; graceful shutdown.

use std::time::Duration;

use tokio::sync::watch;
use tokio::task::JoinHandle;
use tp_store::jobs::{self, JobError, Lease};
use tracing::{Instrument, info, info_span, warn};
use uuid::Uuid;

use crate::pipeline::{Ctx, RunEnd, process};
use crate::planner::Planner;

/// Aborts the wrapped task when dropped (so an aborted run also stops its heartbeat).
struct AbortOnDrop(JoinHandle<()>);

impl Drop for AbortOnDrop {
    fn drop(&mut self) {
        self.0.abort();
    }
}

fn spawn_heartbeat(
    pool: tp_store::PgPool,
    lease: Lease,
    every: Duration,
    lost: watch::Sender<bool>,
) -> AbortOnDrop {
    let run_id = lease.run_id;
    AbortOnDrop(tokio::spawn(
        async move {
            loop {
                tokio::time::sleep(every).await;
                match jobs::heartbeat(&pool, &lease).await {
                    Ok(_) => {}
                    Err(JobError::Fenced(r)) => {
                        warn!(reason = %r, "heartbeat refused; lease lost");
                        let _ = lost.send(true);
                        return;
                    }
                    Err(e) => warn!(error = %e, "heartbeat failed; will retry"),
                }
            }
        }
        .instrument(info_span!("heartbeat", %run_id)),
    ))
}

/// What one iteration did.
#[derive(Debug, Clone, PartialEq)]
pub enum Iteration {
    Idle,
    Ran {
        run_id: Uuid,
        attempt: i32,
        end: RunEnd,
    },
    /// `force` fired mid-run: the lease was released for another worker.
    Released {
        run_id: Uuid,
    },
}

/// Sweep expired leases, claim one run and process it. `force` (e.g. a second Ctrl-C) abandons
/// the in-flight run and releases its lease back to the queue.
pub async fn run_once<P: Planner>(
    ctx: &Ctx<P>,
    mut force: watch::Receiver<bool>,
) -> anyhow::Result<Iteration> {
    let swept = jobs::sweep_expired(&ctx.pool).await?;
    if swept.requeued + swept.failed > 0 {
        info!(requeued = swept.requeued, failed = swept.failed, "sweeper");
    }
    let Some(lease) = jobs::claim_next_with_deadline(
        &ctx.pool,
        &ctx.cfg.worker_id,
        ctx.cfg.lease,
        ctx.cfg.deadline,
    )
    .await?
    else {
        return Ok(Iteration::Idle);
    };
    let span = info_span!("run", run_id = %lease.run_id, attempt = lease.attempt, worker = %ctx.cfg.worker_id);
    async {
        let (lost_tx, lost_rx) = watch::channel(false);
        let _hb = spawn_heartbeat(ctx.pool.clone(), lease.clone(), ctx.cfg.heartbeat, lost_tx);
        tokio::select! {
            end = process(ctx, &lease, lost_rx) => {
                info!(?end, "attempt finished");
                Ok(Iteration::Ran { run_id: lease.run_id, attempt: lease.attempt, end })
            }
            _ = crate::until_true(&mut force) => {
                warn!("forced shutdown; releasing lease");
                match jobs::fail_or_requeue(&ctx.pool, &lease, "worker_shutdown", true, Some(Duration::ZERO)).await {
                    Ok(o) => info!(?o, "lease released"),
                    Err(e) => warn!(error = %e, "could not release lease; it will expire"),
                }
                Ok(Iteration::Released { run_id: lease.run_id })
            }
        }
    }
    .instrument(span)
    .await
}

/// Loop until `stop` is set: stop claiming, finish the in-flight run (or release it on `force`).
pub async fn run_loop<P: Planner>(
    ctx: &Ctx<P>,
    mut stop: watch::Receiver<bool>,
    force: watch::Receiver<bool>,
) -> anyhow::Result<()> {
    info!(worker = %ctx.cfg.worker_id, profile = ctx.model.profile(), "worker started");
    while !*stop.borrow() {
        match run_once(ctx, force.clone()).await {
            Ok(Iteration::Idle) => {
                tokio::select! {
                    _ = tokio::time::sleep(ctx.cfg.idle_poll) => {}
                    _ = crate::until_true(&mut stop) => {}
                }
            }
            Ok(Iteration::Released { .. }) => break,
            Ok(Iteration::Ran { .. }) => {}
            Err(e) => {
                warn!(error = %e, "iteration failed (database unavailable?)");
                tokio::select! {
                    _ = tokio::time::sleep(ctx.cfg.idle_poll * 4) => {}
                    _ = crate::until_true(&mut stop) => {}
                }
            }
        }
    }
    info!("worker stopped");
    Ok(())
}
