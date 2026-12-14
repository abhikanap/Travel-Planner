//! Run event log: gapless per-run sequence allocated under the run row lock.

use std::fmt;

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sqlx::{FromRow, PgConnection, PgPool};
use uuid::Uuid;

use crate::error::{StoreError, StoreResult};
use crate::runs::RunState;

/// Largest page `list_events` returns.
pub const MAX_EVENT_PAGE: i64 = 100;

const EVENT_COLS: &str = "run_id, seq, version, kind, stage, attempt, at, parent_span, duration_ms, \
    outcome, counts, reason_code, evidence_ids";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EventKind {
    RunQueued,
    StageStarted,
    StageFinished,
    ToolFinished,
    RunCompleted,
    RunFailed,
    RunCanceled,
}

impl EventKind {
    pub fn as_str(self) -> &'static str {
        match self {
            EventKind::RunQueued => "run_queued",
            EventKind::StageStarted => "stage_started",
            EventKind::StageFinished => "stage_finished",
            EventKind::ToolFinished => "tool_finished",
            EventKind::RunCompleted => "run_completed",
            EventKind::RunFailed => "run_failed",
            EventKind::RunCanceled => "run_canceled",
        }
    }
}

impl fmt::Display for EventKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl TryFrom<String> for EventKind {
    type Error = String;
    fn try_from(s: String) -> Result<Self, String> {
        Ok(match s.as_str() {
            "run_queued" => EventKind::RunQueued,
            "stage_started" => EventKind::StageStarted,
            "stage_finished" => EventKind::StageFinished,
            "tool_finished" => EventKind::ToolFinished,
            "run_completed" => EventKind::RunCompleted,
            "run_failed" => EventKind::RunFailed,
            "run_canceled" => EventKind::RunCanceled,
            other => return Err(format!("unknown event kind {other:?}")),
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Stage {
    Brief,
    Research,
    Eligibility,
    Scheduling,
    ModelProposal,
    Validation,
    Publication,
}

impl Stage {
    pub fn as_str(self) -> &'static str {
        match self {
            Stage::Brief => "brief",
            Stage::Research => "research",
            Stage::Eligibility => "eligibility",
            Stage::Scheduling => "scheduling",
            Stage::ModelProposal => "model_proposal",
            Stage::Validation => "validation",
            Stage::Publication => "publication",
        }
    }
}

impl fmt::Display for Stage {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Stored event; serializes to the public event envelope of 000 §4.
#[derive(Debug, Clone, PartialEq, Serialize, FromRow)]
pub struct RunEvent {
    pub run_id: Uuid,
    pub seq: i64,
    pub version: i32,
    #[sqlx(try_from = "String")]
    pub kind: EventKind,
    pub stage: Option<String>,
    pub attempt: i32,
    pub at: DateTime<Utc>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub parent_span: Option<String>,
    pub duration_ms: Option<i64>,
    pub outcome: Option<String>,
    pub counts: Option<Value>,
    pub reason_code: Option<String>,
    pub evidence_ids: Vec<String>,
}

/// Event to append. `attempt: None` uses the run's current attempt; `at: None` uses `now()`.
#[derive(Debug, Clone, PartialEq)]
pub struct NewEvent {
    pub kind: EventKind,
    pub stage: Option<Stage>,
    pub attempt: Option<i32>,
    pub at: Option<DateTime<Utc>>,
    pub parent_span: Option<String>,
    pub duration_ms: Option<i64>,
    pub outcome: Option<String>,
    pub counts: Option<Value>,
    pub reason_code: Option<String>,
    pub evidence_ids: Vec<String>,
}

impl NewEvent {
    pub fn new(kind: EventKind) -> Self {
        NewEvent {
            kind,
            stage: None,
            attempt: None,
            at: None,
            parent_span: None,
            duration_ms: None,
            outcome: None,
            counts: None,
            reason_code: None,
            evidence_ids: Vec::new(),
        }
    }
    pub fn stage(mut self, stage: Stage) -> Self {
        self.stage = Some(stage);
        self
    }
}

/// One page of events after an exclusive cursor.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct EventPage {
    pub events: Vec<RunEvent>,
    /// Cursor for the next request: last returned seq, or the input `after` when empty.
    pub next_after: i64,
}

/// Events of an owned run with `seq > after`, ordered by seq, at most `limit` (clamped to 1..=100).
pub async fn list_events(
    pool: &PgPool,
    owner: Uuid,
    run_id: Uuid,
    after: i64,
    limit: i64,
) -> StoreResult<EventPage> {
    let owned: Option<Uuid> =
        sqlx::query_scalar("SELECT id FROM run WHERE id = $1 AND owner_id = $2")
            .bind(run_id)
            .bind(owner)
            .fetch_optional(pool)
            .await?;
    if owned.is_none() {
        return Err(StoreError::NotFound);
    }
    let limit = limit.clamp(1, MAX_EVENT_PAGE);
    let sql = format!(
        "SELECT {EVENT_COLS} FROM run_event WHERE run_id = $1 AND seq > $2 ORDER BY seq LIMIT $3"
    );
    let events = sqlx::query_as::<_, RunEvent>(&sql)
        .bind(run_id)
        .bind(after.max(0))
        .bind(limit)
        .fetch_all(pool)
        .await?;
    let next_after = events.last().map_or(after.max(0), |e| e.seq);
    Ok(EventPage { events, next_after })
}

/// Unfenced append (no lease check): locks the run row, rejects terminal runs, allocates the
/// next seq and commits. W02c adds a lease-fenced variant in `jobs`.
pub async fn append_event(pool: &PgPool, run_id: Uuid, ev: &NewEvent) -> StoreResult<RunEvent> {
    let mut tx = pool.begin().await?;
    let state: Option<String> = sqlx::query_scalar("SELECT state FROM run WHERE id = $1 FOR UPDATE")
        .bind(run_id)
        .fetch_optional(&mut *tx)
        .await?;
    let state = RunState::try_from(state.ok_or(StoreError::NotFound)?)
        .map_err(StoreError::Invalid)?;
    if state.is_terminal() {
        return Err(StoreError::Terminal { state });
    }
    let out = append_event_tx(&mut tx, run_id, ev).await?;
    tx.commit().await?;
    Ok(out)
}

/// Append inside the caller's transaction. Takes (or re-takes) `SELECT … FOR UPDATE` on the
/// run row, so seq allocation is serialized and gapless; also advances `run.last_event_seq`
/// and `run.stage`. Performs no state/lease checks: callers (cancel, W02c fenced writes) do.
pub async fn append_event_tx(
    conn: &mut PgConnection,
    run_id: Uuid,
    ev: &NewEvent,
) -> StoreResult<RunEvent> {
    let locked: Option<(i64, i32)> =
        sqlx::query_as("SELECT last_event_seq, attempt FROM run WHERE id = $1 FOR UPDATE")
            .bind(run_id)
            .fetch_optional(&mut *conn)
            .await?;
    let (last_seq, run_attempt) = locked.ok_or(StoreError::NotFound)?;
    let seq = last_seq + 1;
    let sql = format!(
        "INSERT INTO run_event (run_id, seq, kind, stage, attempt, at, parent_span, duration_ms,
             outcome, counts, reason_code, evidence_ids)
         VALUES ($1, $2, $3, $4, $5, COALESCE($6, now()), $7, $8, $9, $10, $11, $12)
         RETURNING {EVENT_COLS}"
    );
    let event = sqlx::query_as::<_, RunEvent>(&sql)
        .bind(run_id)
        .bind(seq)
        .bind(ev.kind.as_str())
        .bind(ev.stage.map(Stage::as_str))
        .bind(ev.attempt.unwrap_or(run_attempt))
        .bind(ev.at)
        .bind(&ev.parent_span)
        .bind(ev.duration_ms)
        .bind(&ev.outcome)
        .bind(&ev.counts)
        .bind(&ev.reason_code)
        .bind(&ev.evidence_ids)
        .fetch_one(&mut *conn)
        .await?;
    sqlx::query(
        "UPDATE run SET last_event_seq = $2, stage = COALESCE($3, stage), updated_at = now() WHERE id = $1",
    )
    .bind(run_id)
    .bind(seq)
    .bind(ev.stage.map(Stage::as_str))
    .execute(&mut *conn)
    .await?;
    Ok(event)
}
