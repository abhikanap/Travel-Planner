//! Owner-scoped trip CRUD with revision-based optimistic concurrency.

use chrono::{DateTime, Utc};
use serde::Serialize;
use serde_json::Value;
use sqlx::{FromRow, PgPool};
use uuid::Uuid;

use crate::error::{StoreError, StoreResult};

const TRIP_COLS: &str = "id, owner_id, brief, schema_version, revision, created_at, updated_at";

#[derive(Debug, Clone, PartialEq, Serialize, FromRow)]
pub struct Trip {
    pub id: Uuid,
    pub owner_id: Uuid,
    /// Normalized brief JSON (validated by the API/domain before storage).
    pub brief: Value,
    pub schema_version: String,
    pub revision: i64,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

impl Trip {
    /// Strong ETag for the current revision, e.g. `"3"`.
    pub fn etag(&self) -> String {
        format!("\"{}\"", self.revision)
    }
}

/// Parse an `If-Match` value (`"3"`, `W/"3"` or `3`) into a revision.
pub fn parse_if_match(value: &str) -> Option<i64> {
    let v = value.trim();
    let v = v.strip_prefix("W/").unwrap_or(v);
    v.trim_matches('"').parse().ok()
}

/// Create a trip at revision 1. Returns the stored trip (`id`, `revision`, `etag()`).
pub async fn create_trip(
    pool: &PgPool,
    owner: Uuid,
    brief: &Value,
    schema_version: &str,
) -> StoreResult<Trip> {
    let sql = format!(
        "INSERT INTO trip (id, owner_id, brief, schema_version) VALUES ($1, $2, $3, $4) RETURNING {TRIP_COLS}"
    );
    let trip = sqlx::query_as::<_, Trip>(&sql)
        .bind(Uuid::new_v4())
        .bind(owner)
        .bind(brief)
        .bind(schema_version)
        .fetch_one(pool)
        .await
        .map_err(|e| match &e {
            sqlx::Error::Database(d) if d.is_foreign_key_violation() => StoreError::NotFound,
            _ => StoreError::Db(e),
        })?;
    Ok(trip)
}

/// Read a trip; another owner's trip is `NotFound`.
pub async fn get_trip(pool: &PgPool, owner: Uuid, trip_id: Uuid) -> StoreResult<Trip> {
    let sql = format!("SELECT {TRIP_COLS} FROM trip WHERE id = $1 AND owner_id = $2");
    sqlx::query_as::<_, Trip>(&sql)
        .bind(trip_id)
        .bind(owner)
        .fetch_optional(pool)
        .await?
        .ok_or(StoreError::NotFound)
}

/// Replace the brief if `if_match` equals the stored revision; bumps the revision.
/// Existing runs keep their own `request_snapshot`.
pub async fn patch_trip(
    pool: &PgPool,
    owner: Uuid,
    trip_id: Uuid,
    if_match: i64,
    brief: &Value,
) -> StoreResult<Trip> {
    let sql = format!(
        "UPDATE trip SET brief = $4, revision = revision + 1, updated_at = now()
         WHERE id = $1 AND owner_id = $2 AND revision = $3 RETURNING {TRIP_COLS}"
    );
    if let Some(t) = sqlx::query_as::<_, Trip>(&sql)
        .bind(trip_id)
        .bind(owner)
        .bind(if_match)
        .bind(brief)
        .fetch_optional(pool)
        .await?
    {
        return Ok(t);
    }
    let current: Option<i64> =
        sqlx::query_scalar("SELECT revision FROM trip WHERE id = $1 AND owner_id = $2")
            .bind(trip_id)
            .bind(owner)
            .fetch_optional(pool)
            .await?;
    match current {
        None => Err(StoreError::NotFound),
        Some(current) => Err(StoreError::StaleRevision { current }),
    }
}

/// Delete a trip and everything private under it (runs, events, variants, selection,
/// evidence links, idempotency records) in one transaction. Workers holding a lease on
/// a deleted run fail their fenced writes. Returns `false` when there was nothing to
/// delete (already deleted, or another owner's trip), so retries are safe.
pub async fn delete_trip(pool: &PgPool, owner: Uuid, trip_id: Uuid) -> StoreResult<bool> {
    let mut tx = pool.begin().await?;
    let locked: Option<Uuid> =
        sqlx::query_scalar("SELECT id FROM trip WHERE id = $1 AND owner_id = $2 FOR UPDATE")
            .bind(trip_id)
            .bind(owner)
            .fetch_optional(&mut *tx)
            .await?;
    if locked.is_none() {
        tx.commit().await?;
        return Ok(false);
    }
    // Lock the trip's runs in id order so a concurrent publication/cancel finishes first.
    sqlx::query("SELECT id FROM run WHERE trip_id = $1 ORDER BY id FOR UPDATE")
        .bind(trip_id)
        .fetch_all(&mut *tx)
        .await?;
    sqlx::query("DELETE FROM trip WHERE id = $1")
        .bind(trip_id)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    tracing::info!(%trip_id, "trip deleted");
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::parse_if_match;

    #[test]
    fn if_match_forms() {
        assert_eq!(parse_if_match("\"3\""), Some(3));
        assert_eq!(parse_if_match("W/\"12\""), Some(12));
        assert_eq!(parse_if_match(" 7 "), Some(7));
        assert_eq!(parse_if_match("*"), None);
    }
}
