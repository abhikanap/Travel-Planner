//! Connection, migrations and owner identities.

use sqlx::PgPool;
use sqlx::migrate::Migrator;
use sqlx::postgres::PgPoolOptions;
use uuid::Uuid;

use crate::error::StoreResult;

/// Owner used by local fixture mode (seeded by `0001_core.sql`).
pub const LOCAL_OWNER: Uuid = Uuid::from_u128(0x0000_0000_0000_4000_8000_0000_0000_00aa);

/// Migrations embedded at compile time from `<repo>/migrations` (checksummed by sqlx).
pub static MIGRATOR: Migrator = sqlx::migrate!("../../migrations");

/// Open a pool (10 connections) for `url`, e.g. `postgres://tp:…@127.0.0.1:55432/travel_planner`.
pub async fn connect(url: &str) -> StoreResult<PgPool> {
    let pool = PgPoolOptions::new().max_connections(10).connect(url).await?;
    Ok(pool)
}

/// Apply pending migrations; safe to run repeatedly.
pub async fn migrate(pool: &PgPool) -> StoreResult<()> {
    MIGRATOR.run(pool).await?;
    Ok(())
}

/// Return the owner ID for `(issuer, subject)`, creating it if needed.
pub async fn ensure_owner(pool: &PgPool, issuer: &str, subject: &str) -> StoreResult<Uuid> {
    let id: Uuid = sqlx::query_scalar(
        "INSERT INTO owner (id, issuer, subject) VALUES ($1, $2, $3)
         ON CONFLICT (issuer, subject) DO UPDATE SET issuer = EXCLUDED.issuer
         RETURNING id",
    )
    .bind(Uuid::new_v4())
    .bind(issuer)
    .bind(subject)
    .fetch_one(pool)
    .await?;
    Ok(id)
}
