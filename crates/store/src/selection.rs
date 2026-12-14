//! One saved selection per trip, with its own revision.

use chrono::{DateTime, Utc};
use serde::Serialize;
use sqlx::{FromRow, PgPool};
use uuid::Uuid;

use crate::error::{StoreError, StoreResult};

const SEL_COLS: &str = "trip_id, run_id, variant_id, revision, created_at, updated_at";

#[derive(Debug, Clone, PartialEq, Serialize, FromRow)]
pub struct Selection {
    pub trip_id: Uuid,
    pub run_id: Uuid,
    pub variant_id: Uuid,
    pub revision: i64,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

/// Save the chosen variant. `expected_revision` is 0 for the first write, then the current
/// selection revision; mismatch → `StaleRevision`. The variant must belong to a completed run
/// of the same trip (`Invalid` otherwise; composite FKs enforce the same at the schema level).
pub async fn put_selection(
    pool: &PgPool,
    owner: Uuid,
    trip_id: Uuid,
    run_id: Uuid,
    variant_id: Uuid,
    expected_revision: i64,
) -> StoreResult<Selection> {
    let mut tx = pool.begin().await?;
    let trip: Option<Uuid> =
        sqlx::query_scalar("SELECT id FROM trip WHERE id = $1 AND owner_id = $2 FOR UPDATE")
            .bind(trip_id)
            .bind(owner)
            .fetch_optional(&mut *tx)
            .await?;
    if trip.is_none() {
        return Err(StoreError::NotFound);
    }
    let belongs: Option<String> = sqlx::query_scalar(
        "SELECT r.state FROM variant v JOIN run r ON r.id = v.run_id
         WHERE v.id = $1 AND v.run_id = $2 AND r.trip_id = $3 AND r.owner_id = $4",
    )
    .bind(variant_id)
    .bind(run_id)
    .bind(trip_id)
    .bind(owner)
    .fetch_optional(&mut *tx)
    .await?;
    match belongs.as_deref() {
        None => {
            return Err(StoreError::Invalid(
                "variant does not belong to a run of this trip".into(),
            ));
        }
        Some("completed") => {}
        Some(_) => return Err(StoreError::Invalid("run is not completed".into())),
    }

    let current: Option<i64> =
        sqlx::query_scalar("SELECT revision FROM selection WHERE trip_id = $1 FOR UPDATE")
            .bind(trip_id)
            .fetch_optional(&mut *tx)
            .await?;
    let current_rev = current.unwrap_or(0);
    if current_rev != expected_revision {
        return Err(StoreError::StaleRevision { current: current_rev });
    }
    let sql = if current.is_none() {
        format!(
            "INSERT INTO selection (trip_id, run_id, variant_id, revision) VALUES ($1, $2, $3, 1)
             RETURNING {SEL_COLS}"
        )
    } else {
        format!(
            "UPDATE selection SET run_id = $2, variant_id = $3, revision = revision + 1, updated_at = now()
             WHERE trip_id = $1 RETURNING {SEL_COLS}"
        )
    };
    let sel = sqlx::query_as::<_, Selection>(&sql)
        .bind(trip_id)
        .bind(run_id)
        .bind(variant_id)
        .fetch_one(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(sel)
}

/// Saved selection of an owned trip; `NotFound` until selected.
pub async fn get_selection(pool: &PgPool, owner: Uuid, trip_id: Uuid) -> StoreResult<Selection> {
    sqlx::query_as::<_, Selection>(
        "SELECT s.trip_id, s.run_id, s.variant_id, s.revision, s.created_at, s.updated_at
         FROM selection s JOIN trip t ON t.id = s.trip_id
         WHERE s.trip_id = $1 AND t.owner_id = $2",
    )
        .bind(trip_id)
        .bind(owner)
        .fetch_optional(pool)
        .await?
        .ok_or(StoreError::NotFound)
}
