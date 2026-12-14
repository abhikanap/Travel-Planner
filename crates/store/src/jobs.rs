//! Job leases for the planning worker (W02c): claim, heartbeat, fenced writes, sweeper.
//!
//! Lifecycle (`docs/contracts.md` "Worker and storage lifecycle"):
//!
//! * [`claim_next`] takes one eligible queued run in a short transaction with
//!   `FOR UPDATE SKIP LOCKED`, increments `attempt`, sets a fresh lease token and, on the first
//!   claim, `deadline_at`. It emits no event.
//! * [`heartbeat`] extends the lease while the token is current.
//! * [`append_event_fenced`], [`commit_result_fenced`] and [`fail_or_requeue`] lock the run row
//!   and check `state = 'running'` and the lease token before writing, so a worker whose lease
//!   expired and was reclaimed, or whose run was canceled or deleted, cannot write.
//! * [`sweep_expired`] requeues expired leases below both limits (attempts, deadline) and fails
//!   the rest.
//!
//! The lease columns are all-or-nothing and only set while `running` (`run_lease_ck`);
//! `result` is only set together with `state = 'completed'` (`run_result_ck`).

use std::fmt;
use std::time::Duration;

use chrono::{DateTime, Utc};
use serde_json::{Value, json};
use sqlx::{FromRow, PgConnection, PgPool};
use uuid::Uuid;

use crate::error::StoreError;
use crate::events::{EventKind, NewEvent, RunEvent, Stage, append_event_tx};
use crate::runs::RunState;

/// Default lease length.
pub const LEASE: Duration = Duration::from_secs(60);
/// Default heartbeat interval (a quarter of the lease).
pub const HEARTBEAT: Duration = Duration::from_secs(15);
/// Overall wall-clock deadline from the first claim.
pub const DEADLINE: Duration = Duration::from_secs(300);
/// Attempts per run (also the `run.max_attempts` column default).
pub const MAX_ATTEMPTS: i32 = 3;
/// Upper bound for one retry delay.
pub const MAX_RETRY_DELAY: Duration = Duration::from_secs(60);

/// Why a fenced write was refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FenceReason {
    /// The run was reclaimed by another worker (or the lease was released).
    TokenMismatch,
    /// The run was canceled by its owner.
    Canceled,
    /// The run (or its trip) was deleted.
    Deleted,
    /// The run is no longer running (completed, failed or requeued by the sweeper).
    NotRunning(RunState),
    /// The run's overall deadline has passed.
    DeadlineExceeded,
}

impl fmt::Display for FenceReason {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            FenceReason::TokenMismatch => f.write_str("lease token no longer current"),
            FenceReason::Canceled => f.write_str("run was canceled"),
            FenceReason::Deleted => f.write_str("run was deleted"),
            FenceReason::NotRunning(s) => write!(f, "run is {s}"),
            FenceReason::DeadlineExceeded => f.write_str("run deadline exceeded"),
        }
    }
}

#[derive(Debug, thiserror::Error)]
pub enum JobError {
    /// The lease is lost: stop work on this run and do not retry the write.
    #[error("lease lost: {0}")]
    Fenced(FenceReason),
    #[error(transparent)]
    Store(#[from] StoreError),
}

impl From<sqlx::Error> for JobError {
    fn from(e: sqlx::Error) -> Self {
        JobError::Store(StoreError::Db(e))
    }
}

impl JobError {
    pub fn is_fenced(&self) -> bool {
        matches!(self, JobError::Fenced(_))
    }
}

pub type JobResult<T> = Result<T, JobError>;

/// A claimed run. Pass it to every fenced write. Holds no connection.
#[derive(Debug, Clone)]
pub struct Lease {
    pub run_id: Uuid,
    pub trip_id: Uuid,
    pub owner_id: Uuid,
    pub token: Uuid,
    pub worker_id: String,
    /// 1-based attempt number of this claim.
    pub attempt: i32,
    pub max_attempts: i32,
    pub trip_revision: i64,
    /// Brief captured when the run was admitted.
    pub request_snapshot: Value,
    pub manifest_digest: Option<String>,
    pub expires_at: DateTime<Utc>,
    pub deadline_at: DateTime<Utc>,
    /// Lease length used for heartbeats.
    pub lease: Duration,
}

#[derive(FromRow)]
struct ClaimRow {
    id: Uuid,
    trip_id: Uuid,
    owner_id: Uuid,
    attempt: i32,
    max_attempts: i32,
    trip_revision: i64,
    request_snapshot: Value,
    manifest_digest: Option<String>,
    lease_expires_at: DateTime<Utc>,
    deadline_at: DateTime<Utc>,
}

fn secs(d: Duration) -> f64 {
    d.as_secs_f64()
}

/// Claim the oldest eligible queued run, or `None` when there is no work.
///
/// Eligible: `state = 'queued'`, `next_eligible_at <= now()`, `attempt < max_attempts` and the
/// deadline (if set) not yet passed. Concurrent claimers skip each other's locked rows.
pub async fn claim_next(
    pool: &PgPool,
    worker_id: &str,
    lease: Duration,
) -> JobResult<Option<Lease>> {
    claim_next_with_deadline(pool, worker_id, lease, DEADLINE).await
}

/// [`claim_next`] with an explicit overall deadline (tests use short ones).
pub async fn claim_next_with_deadline(
    pool: &PgPool,
    worker_id: &str,
    lease: Duration,
    deadline: Duration,
) -> JobResult<Option<Lease>> {
    let token = Uuid::new_v4();
    let row = sqlx::query_as::<_, ClaimRow>(
        "WITH c AS (
             SELECT id FROM run
             WHERE state = 'queued' AND next_eligible_at <= now() AND attempt < max_attempts
               AND (deadline_at IS NULL OR deadline_at > now())
             ORDER BY next_eligible_at, created_at, id
             LIMIT 1
             FOR UPDATE SKIP LOCKED)
         UPDATE run r SET state = 'running', attempt = r.attempt + 1,
             lease_owner = $1, lease_token = $2,
             lease_expires_at = now() + make_interval(secs => $3),
             heartbeat_at = now(),
             deadline_at = COALESCE(r.deadline_at, now() + make_interval(secs => $4)),
             error_code = NULL, updated_at = now()
         FROM c WHERE r.id = c.id
         RETURNING r.id, r.trip_id, r.owner_id, r.attempt, r.max_attempts, r.trip_revision,
             r.request_snapshot, r.manifest_digest, r.lease_expires_at, r.deadline_at",
    )
    .bind(worker_id)
    .bind(token)
    .bind(secs(lease))
    .bind(secs(deadline))
    .fetch_optional(pool)
    .await?;
    Ok(row.map(|r| {
        tracing::info!(run_id = %r.id, attempt = r.attempt, worker_id, "lease acquired");
        Lease {
            run_id: r.id,
            trip_id: r.trip_id,
            owner_id: r.owner_id,
            token,
            worker_id: worker_id.to_owned(),
            attempt: r.attempt,
            max_attempts: r.max_attempts,
            trip_revision: r.trip_revision,
            request_snapshot: r.request_snapshot,
            manifest_digest: r.manifest_digest,
            expires_at: r.lease_expires_at,
            deadline_at: r.deadline_at,
            lease,
        }
    }))
}

#[derive(FromRow)]
struct FenceRow {
    state: String,
    lease_token: Option<Uuid>,
}

/// Lock the run row and check that `lease` is still current.
async fn check_fence(conn: &mut PgConnection, lease: &Lease) -> JobResult<()> {
    let row = sqlx::query_as::<_, FenceRow>(
        "SELECT state, lease_token FROM run WHERE id = $1 FOR UPDATE",
    )
    .bind(lease.run_id)
    .fetch_optional(&mut *conn)
    .await?;
    let Some(row) = row else {
        return Err(JobError::Fenced(FenceReason::Deleted));
    };
    let state = RunState::try_from(row.state).map_err(StoreError::Invalid)?;
    match state {
        RunState::Running if row.lease_token == Some(lease.token) => Ok(()),
        RunState::Running | RunState::Queued => Err(JobError::Fenced(FenceReason::TokenMismatch)),
        RunState::Canceled => Err(JobError::Fenced(FenceReason::Canceled)),
        s => Err(JobError::Fenced(FenceReason::NotRunning(s))),
    }
}

/// Extend the lease by `lease.lease` from now. Returns the new expiry.
///
/// Fails with `Fenced` when the token is no longer current, the run was canceled or deleted,
/// or the overall deadline has passed (the lease is then left to expire for the sweeper).
pub async fn heartbeat(pool: &PgPool, lease: &Lease) -> JobResult<DateTime<Utc>> {
    let mut tx = pool.begin().await?;
    check_fence(&mut tx, lease).await?;
    let renewed: Option<DateTime<Utc>> = sqlx::query_scalar(
        "UPDATE run SET lease_expires_at = now() + make_interval(secs => $3), heartbeat_at = now(),
             updated_at = now()
         WHERE id = $1 AND lease_token = $2 AND (deadline_at IS NULL OR deadline_at > now())
         RETURNING lease_expires_at",
    )
    .bind(lease.run_id)
    .bind(lease.token)
    .bind(secs(lease.lease))
    .fetch_optional(&mut *tx)
    .await?;
    tx.commit().await?;
    renewed.ok_or(JobError::Fenced(FenceReason::DeadlineExceeded))
}

/// Append a public event if the lease is current (lock run, check state and token, then
/// [`append_event_tx`]). The event's attempt is forced to the lease's attempt.
pub async fn append_event_fenced(
    pool: &PgPool,
    lease: &Lease,
    ev: NewEvent,
) -> JobResult<RunEvent> {
    let mut tx = pool.begin().await?;
    check_fence(&mut tx, lease).await?;
    let mut ev = ev;
    ev.attempt = Some(lease.attempt);
    let out = append_event_tx(&mut tx, lease.run_id, &ev).await?;
    tx.commit().await?;
    Ok(out)
}

/// One published variant (000 §4 `Variant`, stored whole in `payload`).
#[derive(Debug, Clone, PartialEq)]
pub struct NewVariant {
    /// Also the `variant_id` inside `payload`.
    pub id: Uuid,
    pub label: String,
    /// 1..=4, unique per run.
    pub rank: i32,
    pub cash_total_minor: i64,
    pub holds_total_minor: i64,
    pub currency: String,
    pub payload: Value,
}

/// Evidence actually used by the run (`run_evidence`).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct EvidenceRef {
    /// `source_version | offer | clause | place | route_leg | registry_release`
    pub kind: String,
    pub id: String,
    pub version: i32,
}

impl EvidenceRef {
    pub fn new(kind: &str, id: impl Into<String>, version: i32) -> Self {
        EvidenceRef {
            kind: kind.to_owned(),
            id: id.into(),
            version,
        }
    }
}

/// Publish the result in one transaction: variant rows, `run_evidence`, `run.result`,
/// `state = 'completed'`, `finished_at`, lease cleared and the `run_completed` event.
/// Nothing is written if the lease is not current (e.g. the run was canceled meanwhile).
/// Zero variants is a valid completed result (missing-label reasons live in `result_json`).
pub async fn commit_result_fenced(
    pool: &PgPool,
    lease: &Lease,
    variants: &[NewVariant],
    result_json: &Value,
    evidence: &[EvidenceRef],
) -> JobResult<RunEvent> {
    let mut tx = pool.begin().await?;
    check_fence(&mut tx, lease).await?;
    for v in variants {
        sqlx::query(
            "INSERT INTO variant (id, run_id, label, rank, cash_total_minor, holds_total_minor, currency, payload)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8)",
        )
        .bind(v.id)
        .bind(lease.run_id)
        .bind(&v.label)
        .bind(v.rank)
        .bind(v.cash_total_minor)
        .bind(v.holds_total_minor)
        .bind(&v.currency)
        .bind(&v.payload)
        .execute(&mut *tx)
        .await?;
    }
    for e in evidence {
        sqlx::query(
            "INSERT INTO run_evidence (run_id, evidence_kind, evidence_id, evidence_version)
             VALUES ($1, $2, $3, $4) ON CONFLICT DO NOTHING",
        )
        .bind(lease.run_id)
        .bind(&e.kind)
        .bind(&e.id)
        .bind(e.version)
        .execute(&mut *tx)
        .await?;
    }
    sqlx::query(
        "UPDATE run SET state = 'completed', result = $2, finished_at = now(), error_code = NULL,
             lease_owner = NULL, lease_token = NULL, lease_expires_at = NULL, updated_at = now()
         WHERE id = $1",
    )
    .bind(lease.run_id)
    .bind(result_json)
    .execute(&mut *tx)
    .await?;
    let missing = result_json["missing_labels"].as_array().map_or(0, Vec::len);
    let mut ev = NewEvent::new(EventKind::RunCompleted);
    ev.attempt = Some(lease.attempt);
    ev.outcome = Some("completed".into());
    ev.counts = Some(json!({"variants": variants.len(), "missing_labels": missing}));
    let out = append_event_tx(&mut tx, lease.run_id, &ev).await?;
    tx.commit().await?;
    tracing::info!(run_id = %lease.run_id, variants = variants.len(), "run completed");
    Ok(out)
}

/// What [`fail_or_requeue`] did.
#[derive(Debug, Clone, PartialEq)]
pub enum FailOutcome {
    /// Back to `queued`, eligible again at the given instant.
    Requeued { next_eligible_at: DateTime<Utc> },
    /// Terminal `failed` with a `run_failed` event.
    Failed,
}

/// Bounded exponential backoff with jitter: base 1 s doubling per attempt, ±50 % jitter,
/// at least `retry_after` (provider hint), at most [`MAX_RETRY_DELAY`].
pub fn retry_delay(attempt: i32, retry_after: Option<Duration>) -> Duration {
    let base = Duration::from_secs(1u64 << attempt.clamp(1, 6).saturating_sub(1));
    // Jitter from a v4 UUID's random bits: avoids a rand dependency.
    let r = (Uuid::new_v4().as_u128() % 1000) as f64 / 1000.0; // [0, 1)
    let jittered = base.mul_f64(0.5 + r);
    jittered
        .max(retry_after.unwrap_or_default())
        .min(MAX_RETRY_DELAY)
}

/// End this attempt after an error. Retryable errors below the attempt limit (and whose retry
/// would start before the deadline) go back to `queued` with a jittered delay and a
/// `stage_finished`/`retrying` event on the current stage; everything else becomes `failed`
/// with a `run_failed` event. The lease is cleared either way.
pub async fn fail_or_requeue(
    pool: &PgPool,
    lease: &Lease,
    error_code: &str,
    retryable: bool,
    retry_after: Option<Duration>,
) -> JobResult<FailOutcome> {
    let mut tx = pool.begin().await?;
    check_fence(&mut tx, lease).await?;
    let (attempt, max_attempts, deadline_at, stage): (
        i32,
        i32,
        Option<DateTime<Utc>>,
        Option<String>,
    ) = sqlx::query_as("SELECT attempt, max_attempts, deadline_at, stage FROM run WHERE id = $1")
        .bind(lease.run_id)
        .fetch_one(&mut *tx)
        .await?;
    let delay = retry_delay(attempt, retry_after);
    let next = Utc::now() + chrono::Duration::from_std(delay).unwrap_or_default();
    let can_retry = retryable && attempt < max_attempts && deadline_at.is_none_or(|d| next < d);
    let outcome = if can_retry {
        let next_eligible_at: DateTime<Utc> = sqlx::query_scalar(
            "UPDATE run SET state = 'queued', error_code = $2,
                 next_eligible_at = now() + make_interval(secs => $3),
                 lease_owner = NULL, lease_token = NULL, lease_expires_at = NULL, updated_at = now()
             WHERE id = $1 RETURNING next_eligible_at",
        )
        .bind(lease.run_id)
        .bind(error_code)
        .bind(secs(delay))
        .fetch_one(&mut *tx)
        .await?;
        if let Some(stage) = stage.as_deref().and_then(parse_stage) {
            let mut ev = NewEvent::new(EventKind::StageFinished).stage(stage);
            ev.attempt = Some(lease.attempt);
            ev.outcome = Some("retrying".into());
            ev.reason_code = Some(error_code.to_owned());
            append_event_tx(&mut tx, lease.run_id, &ev).await?;
        }
        FailOutcome::Requeued { next_eligible_at }
    } else {
        mark_failed(&mut tx, lease.run_id, error_code, Some(lease.attempt)).await?;
        FailOutcome::Failed
    };
    tx.commit().await?;
    tracing::warn!(run_id = %lease.run_id, attempt, error_code, ?outcome, "attempt ended with error");
    Ok(outcome)
}

async fn mark_failed(
    conn: &mut PgConnection,
    run_id: Uuid,
    error_code: &str,
    attempt: Option<i32>,
) -> JobResult<()> {
    sqlx::query(
        "UPDATE run SET state = 'failed', error_code = $2, finished_at = now(),
             lease_owner = NULL, lease_token = NULL, lease_expires_at = NULL, updated_at = now()
         WHERE id = $1",
    )
    .bind(run_id)
    .bind(error_code)
    .execute(&mut *conn)
    .await?;
    let mut ev = NewEvent::new(EventKind::RunFailed);
    ev.attempt = attempt;
    ev.outcome = Some("failed".into());
    ev.reason_code = Some(error_code.to_owned());
    append_event_tx(conn, run_id, &ev).await?;
    Ok(())
}

/// Parse a stored stage name.
pub fn parse_stage(s: &str) -> Option<Stage> {
    Some(match s {
        "brief" => Stage::Brief,
        "research" => Stage::Research,
        "eligibility" => Stage::Eligibility,
        "scheduling" => Stage::Scheduling,
        "model_proposal" => Stage::ModelProposal,
        "validation" => Stage::Validation,
        "publication" => Stage::Publication,
        _ => return None,
    })
}

/// Counts from one [`sweep_expired`] pass.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct SweepReport {
    /// Expired leases put back in the queue.
    pub requeued: u64,
    /// Expired leases (or queued runs past their deadline) marked failed.
    pub failed: u64,
}

#[derive(FromRow)]
struct SweepRow {
    state: String,
    attempt: i32,
    max_attempts: i32,
    past_deadline: bool,
    stage: Option<String>,
}

/// Requeue runs whose lease expired while below both limits; fail those that used their last
/// attempt (`attempts_exhausted`) or passed the deadline (`deadline_exceeded`). Queued runs
/// past their deadline are failed too. Each run is handled in its own short transaction and
/// rows locked by a live worker are skipped.
pub async fn sweep_expired(pool: &PgPool) -> JobResult<SweepReport> {
    let ids: Vec<Uuid> = sqlx::query_scalar(
        "SELECT id FROM run
         WHERE (state = 'running' AND lease_expires_at < now())
            OR (state = 'queued' AND deadline_at IS NOT NULL AND deadline_at <= now())
         ORDER BY id LIMIT 500",
    )
    .fetch_all(pool)
    .await?;
    let mut report = SweepReport::default();
    for id in ids {
        let mut tx = pool.begin().await?;
        let row = sqlx::query_as::<_, SweepRow>(
            "SELECT state, attempt, max_attempts, stage,
                 COALESCE(deadline_at <= now(), false) AS past_deadline
             FROM run
             WHERE id = $1 AND ((state = 'running' AND lease_expires_at < now())
                 OR (state = 'queued' AND deadline_at IS NOT NULL AND deadline_at <= now()))
             FOR UPDATE SKIP LOCKED",
        )
        .bind(id)
        .fetch_optional(&mut *tx)
        .await?;
        let Some(row) = row else {
            tx.commit().await?;
            continue;
        };
        let exhausted = row.attempt >= row.max_attempts;
        if row.state == "queued" || exhausted || row.past_deadline {
            let code = if row.past_deadline && !exhausted {
                "deadline_exceeded"
            } else {
                "attempts_exhausted"
            };
            mark_failed(&mut tx, id, code, None).await?;
            report.failed += 1;
            tracing::warn!(run_id = %id, attempt = row.attempt, code, "sweeper failed run");
        } else {
            sqlx::query(
                "UPDATE run SET state = 'queued', error_code = 'lease_expired', next_eligible_at = now(),
                     lease_owner = NULL, lease_token = NULL, lease_expires_at = NULL, updated_at = now()
                 WHERE id = $1",
            )
            .bind(id)
            .execute(&mut *tx)
            .await?;
            if let Some(stage) = row.stage.as_deref().and_then(parse_stage) {
                let mut ev = NewEvent::new(EventKind::StageFinished).stage(stage);
                ev.outcome = Some("retrying".into());
                ev.reason_code = Some("lease_expired".into());
                append_event_tx(&mut tx, id, &ev).await?;
            }
            report.requeued += 1;
            tracing::warn!(run_id = %id, attempt = row.attempt, "sweeper requeued expired lease");
        }
        tx.commit().await?;
    }
    Ok(report)
}

/// The event table has no `tool` column yet, so `tool_finished` rows carry the public tool
/// name in `parent_span` as `<parent span>/<tool>` (e.g. `research-1/offers.search`).
/// [`split_tool_span`] recovers `(parent_span, tool)` for the wire shape.
pub fn tool_span(parent_span: &str, tool: &str) -> String {
    format!("{parent_span}/{tool}")
}

/// Inverse of [`tool_span`]: `("research-1", Some("offers.search"))`; a plain span gives
/// `(span, None)`.
pub fn split_tool_span(parent_span: &str) -> (&str, Option<&str>) {
    match parent_span.split_once('/') {
        Some((p, t)) => (p, Some(t)),
        None => (parent_span, None),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn retry_delay_is_bounded_and_respects_hint() {
        for attempt in 1..=3 {
            for _ in 0..50 {
                let d = retry_delay(attempt, None);
                let base = 1u64 << (attempt - 1);
                assert!(d >= Duration::from_millis(base * 500), "{d:?}");
                assert!(d < Duration::from_millis(base * 1500), "{d:?}");
            }
        }
        assert_eq!(
            retry_delay(1, Some(Duration::from_secs(10))),
            Duration::from_secs(10)
        );
        assert_eq!(
            retry_delay(1, Some(Duration::from_secs(600))),
            MAX_RETRY_DELAY
        );
    }

    #[test]
    fn tool_span_round_trips() {
        let s = tool_span("research-1", "offers.search");
        assert_eq!(split_tool_span(&s), ("research-1", Some("offers.search")));
        assert_eq!(split_tool_span("research-1"), ("research-1", None));
    }
}
