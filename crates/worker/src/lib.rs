//! tp-worker: the planning worker (W02c). See `specs/000-interfaces.md` and
//! `docs/contracts.md` "Worker and storage lifecycle".

pub mod config;
pub mod domain;
pub mod model;
pub mod pipeline;
pub mod planner;
pub mod runner;

pub use config::WorkerConfig;
pub use domain::DomainPlanner;
pub use pipeline::{Ctx, RunEnd, validate_result};
pub use runner::{Iteration, run_loop, run_once};

/// Resolve once the watch value is `true` (or the sender is gone). Returns `()` so no
/// non-`Send` borrow guard is held across `select!`.
pub(crate) async fn until_true(rx: &mut tokio::sync::watch::Receiver<bool>) {
    let _ = rx.wait_for(|v| *v).await;
}
