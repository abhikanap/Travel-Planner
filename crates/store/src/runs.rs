//! Run creation (idempotent), status, cancellation and published results.

use std::fmt;

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sqlx::{FromRow, PgConnection, PgPool};
use uuid::Uuid;

use crate::error::{StoreError, StoreResult};
use crate::events::{EventKind, NewEvent, append_event_tx};

pub(crate) const RUN_COLS: &str = "id, trip_id, owner_id, trip_revision, request_snapshot, manifest_digest, \
    state, stage, attempt, max_attempts, lease_owner, lease_token, lease_expires_at, heartbeat_at, \
    next_eligible_at, deadline_at, error_code, last_event_seq, result, created_at, updated_at, finished_at";

const OP_CREATE_RUN: &str = "create_run";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RunState {
    Queued,
    Running,
    Completed,
    Failed,
    Canceled,
}

impl RunState {
    pub fn as_str(self) -> &'static str {
        match self {
            RunState::Queued => "queued",
            RunState::Running => "running",
            RunState::Completed => "completed",
            RunState::Failed => "failed",
            RunState::Canceled => "canceled",
        }
    }
    pub fn is_terminal(self) -> bool {
        matches!(self, RunState::Completed | RunState::Failed | RunState::Canceled)
    }
}

impl fmt::Display for RunState {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl TryFrom<String> for RunState {
    type Error = String;
    fn try_from(s: String) -> Result<Self, String> {
        Ok(match s.as_str() {
            "queued" => RunState::Queued,
            "running" => RunState::Running,
            "completed" => RunState::Completed,
            "failed" => RunState::Failed,
            "canceled" => RunState::Canceled,
            other => return Err(format!("unknown run state {other:?}")),
        })
    }
}

/// Full run row, including lease columns used by W02c. Not `Serialize`: use [`Run::status`]
/// for the public wire shape so lease tokens never leave the server.
#[derive(Debug, Clone, FromRow)]
pub struct Run {
    pub id: Uuid,
    pub trip_id: Uuid,
    pub owner_id: Uuid,
    pub trip_revision: i64,
    pub request_snapshot: Value,
    pub manifest_digest: Option<String>,
    #[sqlx(try_from = "String")]
    pub state: RunState,
    pub stage: Option<String>,
    pub attempt: i32,
    pub max_attempts: i32,
    pub lease_owner: Option<String>,
    pub lease_token: Option<Uuid>,
    pub lease_expires_at: Option<DateTime<Utc>>,
    pub heartbeat_at: Option<DateTime<Utc>>,
    pub next_eligible_at: DateTime<Utc>,
    pub deadline_at: Option<DateTime<Utc>>,
    pub error_code: Option<String>,
    pub last_event_seq: i64,
    pub result: Option<Value>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    pub finished_at: Option<DateTime<Utc>>,
}

/// Public run status (000 §4 `GET /runs/{id}`).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct RunStatus {
    pub run_id: Uuid,
    pub trip_id: Uuid,
    pub state: RunState,
    pub stage: Option<String>,
    pub attempt: i32,
    pub last_event_seq: i64,
    pub error_code: Option<String>,
    pub result_url: Option<String>,
}

impl Run {
    pub fn status(&self) -> RunStatus {
        RunStatus {
            run_id: self.id,
            trip_id: self.trip_id,
            state: self.state,
            stage: self.stage.clone(),
            attempt: self.attempt,
            last_event_seq: self.last_event_seq,
            error_code: self.error_code.clone(),
            result_url: (self.state == RunState::Completed)
                .then(|| format!("/api/v1/runs/{}/variants", self.id)),
        }
    }
}

#[derive(Debug, Clone)]
pub struct CreateRunOutcome {
    pub run: Run,
    /// `false` when an earlier request with the same key and body already created the run.
    pub created: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, FromRow)]
pub struct VariantRow {
    pub id: Uuid,
    pub run_id: Uuid,
    pub label: String,
    pub rank: i32,
    pub cash_total_minor: i64,
    pub holds_total_minor: i64,
    pub currency: String,
    /// Full Variant wire object (000 §4).
    pub payload: Value,
    pub created_at: DateTime<Utc>,
}

/// Published result of a completed run: variants by rank, plus `run.result`
/// (`missing_labels`, `warnings`, `model`).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct RunResult {
    pub run_id: Uuid,
    pub variants: Vec<VariantRow>,
    pub result: Value,
}

#[derive(FromRow)]
struct IdemRow {
    request_hash: String,
    resource_id: Uuid,
    trip_id: Option<Uuid>,
}

pub(crate) async fn fetch_run(
    conn: &mut PgConnection,
    owner: Uuid,
    run_id: Uuid,
    lock: bool,
) -> StoreResult<Run> {
    let sql = format!(
        "SELECT {RUN_COLS} FROM run WHERE id = $1 AND owner_id = $2{}",
        if lock { " FOR UPDATE" } else { "" }
    );
    sqlx::query_as::<_, Run>(&sql)
        .bind(run_id)
        .bind(owner)
        .fetch_optional(conn)
        .await?
        .ok_or(StoreError::NotFound)
}

async fn replay(
    conn: &mut PgConnection,
    owner: Uuid,
    trip_id: Uuid,
    body_hash: &str,
    rec: IdemRow,
) -> StoreResult<CreateRunOutcome> {
    if rec.request_hash != body_hash || rec.trip_id != Some(trip_id) {
        return Err(StoreError::IdempotencyConflict);
    }
    let run = fetch_run(conn, owner, rec.resource_id, false).await?;
    Ok(CreateRunOutcome { run, created: false })
}

async fn find_idem(
    conn: &mut PgConnection,
    owner: Uuid,
    key: &str,
) -> StoreResult<Option<IdemRow>> {
    Ok(sqlx::query_as::<_, IdemRow>(
        "SELECT request_hash, resource_id, trip_id FROM idempotency_record
         WHERE owner_id = $1 AND operation = $2 AND client_key = $3",
    )
    .bind(owner)
    .bind(OP_CREATE_RUN)
    .bind(key)
    .fetch_optional(conn)
    .await?)
}

/// Create a queued run for `trip_id` at `trip_revision`.
///
/// * Same `idempotency_key` and `body_hash` → returns the existing run (`created: false`),
///   even under concurrent submits.
/// * Same key with a different body hash or trip → `IdempotencyConflict`.
/// * `trip_revision` not current → `StaleRevision`.
///
/// The run row, its `run_queued` event (seq 1) and the idempotency record commit together.
pub async fn create_run(
    pool: &PgPool,
    owner: Uuid,
    trip_id: Uuid,
    trip_revision: i64,
    idempotency_key: &str,
    body_hash: &str,
) -> StoreResult<CreateRunOutcome> {
    if idempotency_key.is_empty() || idempotency_key.len() > 255 {
        return Err(StoreError::Invalid("idempotency key must be 1-255 characters".into()));
    }
    let mut tx = pool.begin().await?;

    if let Some(rec) = find_idem(&mut tx, owner, idempotency_key).await? {
        let out = replay(&mut tx, owner, trip_id, body_hash, rec).await?;
        tx.commit().await?;
        return Ok(out);
    }

    let trip: Option<(i64, Value)> = sqlx::query_as(
        "SELECT revision, brief FROM trip WHERE id = $1 AND owner_id = $2 FOR SHARE",
    )
    .bind(trip_id)
    .bind(owner)
    .fetch_optional(&mut *tx)
    .await?;
    let Some((current, brief)) = trip else {
        return Err(StoreError::NotFound);
    };
    if current != trip_revision {
        return Err(StoreError::StaleRevision { current });
    }

    let run_id = Uuid::new_v4();
    let response = json!({"run_id": run_id, "state": "queued"});
    // Blocks behind a concurrent insert of the same key, then yields nothing once it commits.
    let inserted: Option<Uuid> = sqlx::query_scalar(
        "INSERT INTO idempotency_record (owner_id, operation, client_key, request_hash, resource_id, trip_id, response)
         VALUES ($1, $2, $3, $4, $5, $6, $7)
         ON CONFLICT (owner_id, operation, client_key) DO NOTHING
         RETURNING resource_id",
    )
    .bind(owner)
    .bind(OP_CREATE_RUN)
    .bind(idempotency_key)
    .bind(body_hash)
    .bind(run_id)
    .bind(trip_id)
    .bind(&response)
    .fetch_optional(&mut *tx)
    .await?;
    if inserted.is_none() {
        let rec = find_idem(&mut tx, owner, idempotency_key)
            .await?
            .ok_or(StoreError::NotFound)?;
        let out = replay(&mut tx, owner, trip_id, body_hash, rec).await?;
        tx.commit().await?;
        return Ok(out);
    }

    let digest: Option<String> = sqlx::query_scalar(
        "SELECT digest FROM registry_release WHERE kind = 'fixture' ORDER BY created_at DESC, digest LIMIT 1",
    )
    .fetch_optional(&mut *tx)
    .await?;

    sqlx::query(
        "INSERT INTO run (id, trip_id, owner_id, trip_revision, request_snapshot, manifest_digest)
         VALUES ($1, $2, $3, $4, $5, $6)",
    )
    .bind(run_id)
    .bind(trip_id)
    .bind(owner)
    .bind(trip_revision)
    .bind(&brief)
    .bind(&digest)
    .execute(&mut *tx)
    .await?;
    append_event_tx(&mut tx, run_id, &NewEvent::new(EventKind::RunQueued)).await?;
    let run = fetch_run(&mut tx, owner, run_id, false).await?;
    tx.commit().await?;
    tracing::info!(%run_id, %trip_id, "run queued");
    Ok(CreateRunOutcome { run, created: true })
}

/// Read a run; another owner's run is `NotFound`.
pub async fn get_run(pool: &PgPool, owner: Uuid, run_id: Uuid) -> StoreResult<Run> {
    let mut conn = pool.acquire().await?;
    fetch_run(&mut conn, owner, run_id, false).await
}

/// Cancel a queued or running run: clears the lease (invalidating the worker's token) and
/// appends `run_canceled`, serialized on the run row. Terminal runs are returned unchanged.
pub async fn cancel_run(pool: &PgPool, owner: Uuid, run_id: Uuid) -> StoreResult<Run> {
    let mut tx = pool.begin().await?;
    let run = fetch_run(&mut tx, owner, run_id, true).await?;
    if run.state.is_terminal() {
        tx.commit().await?;
        return Ok(run);
    }
    sqlx::query(
        "UPDATE run SET state = 'canceled', lease_owner = NULL, lease_token = NULL,
             lease_expires_at = NULL, finished_at = now(), updated_at = now()
         WHERE id = $1",
    )
    .bind(run_id)
    .execute(&mut *tx)
    .await?;
    let mut ev = NewEvent::new(EventKind::RunCanceled);
    ev.reason_code = Some("canceled_by_owner".into());
    append_event_tx(&mut tx, run_id, &ev).await?;
    let run = fetch_run(&mut tx, owner, run_id, false).await?;
    tx.commit().await?;
    Ok(run)
}

/// Published variants (by rank) and result metadata. `Pending` unless the run completed.
pub async fn get_variants(pool: &PgPool, owner: Uuid, run_id: Uuid) -> StoreResult<RunResult> {
    let mut tx = pool.begin().await?;
    let run = fetch_run(&mut tx, owner, run_id, false).await?;
    if run.state != RunState::Completed {
        return Err(StoreError::Pending { state: run.state });
    }
    let variants = sqlx::query_as::<_, VariantRow>(
        "SELECT id, run_id, label, rank, cash_total_minor, holds_total_minor, currency, payload, created_at
         FROM variant WHERE run_id = $1 ORDER BY rank",
    )
    .bind(run_id)
    .fetch_all(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(RunResult {
        run_id,
        variants,
        result: run.result.unwrap_or_else(|| json!({})),
    })
}
